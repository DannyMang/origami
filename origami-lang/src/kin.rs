use crate::{_exit, HEAVY, SERVING, heft, kill, list};
use boa_engine::{Context, JsArgs, JsResult, JsValue, js_string, object::builtins::JsArray};
use std::{
    cell::{Cell, RefCell},
    os::unix::process::parent_id,
    process, ptr, slice,
    sync::atomic::{
        AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn mmap(at: *mut u64, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u64;
    fn munmap(at: *mut u64, len: usize) -> i32;
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
}

const UNITS: usize = ROOM / 2;
const ROOM: usize = 1 << 25;
const LEN: usize = (1 + UNITS + ROOM) * 8;
pub const SLIM: u64 = 256 << 20;
const SPLIT: u64 = 220 << 20;
const SOON: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 5 });
const ROLLED: u64 = 252;
const OURS: u64 = 253;
const DONE: u64 = 254;
const FAILED: u64 = 255;

#[derive(Default)]
struct Kin {
    free: bool,
    due: bool,
    spent: Duration,
    began: Option<Instant>,
    shared: Option<*mut u64>,
    kids: Vec<i32>,
    me: Option<u64>,
}

thread_local! {
    static KIN: RefCell<Kin> = RefCell::default();
    pub static FULL: Cell<bool> = const { Cell::new(false) };
}

fn cell(base: *mut u64, i: usize) -> &'static AtomicU64 {
    unsafe { &*base.add(i).cast() }
}

impl Kin {
    fn split(&mut self) {
        let n = thread::available_parallelism().map_or(1, |n| n.get()) - 1;
        if n == 0 || if cfg!(test) { FULL.get() } else { heft(process::id()) > SPLIT } {
            return;
        }
        let base = unsafe { mmap(ptr::null_mut(), LEN, 3, 0x1001, -1, 0) };
        if base as isize == -1 {
            return;
        }
        for k in 0..n.min(250) as u64 {
            match unsafe { fork() } {
                0 => {
                    let _ = rand::rng().reseed();
                    (self.me, self.kids) = (Some(k), vec![]);
                    break;
                }
                pid if pid > 0 => self.kids.push(pid),
                _ => break,
            }
        }
        self.shared = Some(base);
    }

    fn claim(&mut self, u: usize) -> i32 {
        if self.free && self.spent > SOON {
            (self.free, self.due) = (false, true);
            self.split();
        }
        let free = |base, by| cell(base, 1 + u).compare_exchange(0, by, Relaxed, Relaxed).is_ok();
        match (
            self.shared.filter(|b| u < UNITS && cell(*b, 0).load(Relaxed) < ROOM as u64),
            self.me,
        ) {
            (Some(base), Some(k)) => {
                if heft(process::id()) > HEAVY || parent_id() == 1 {
                    unsafe { _exit(1) }
                }
                3 - free(base, k + 1) as i32
            }
            (None, Some(_)) => 3,
            (Some(base), None) if !free(base, OURS) => 0,
            _ => {
                self.began = Some(Instant::now());
                1
            }
        }
    }

    fn give(&mut self, u: usize, s: Option<Vec<f64>>, rolled: bool) {
        self.spent += self.began.take().map_or(Duration::ZERO, |b| b.elapsed());
        let (Some(base), Some(_)) = (self.shared.filter(|_| u < UNITS), self.me) else {
            return;
        };
        let word = s.and_then(|s| {
            let at = cell(base, 0).fetch_add(s.len() as u64 + 1, Relaxed) as usize;
            (at + s.len() < ROOM).then(|| unsafe {
                let room = base.add(1 + UNITS + at);
                room.write(s.len() as u64);
                s.iter().enumerate().for_each(|(j, v)| room.add(1 + j).write(v.to_bits()));
                (at as u64) << 8 | if rolled { ROLLED } else { DONE }
            })
        });
        cell(base, 1 + u).store(word.unwrap_or(FAILED), Release);
    }

    fn take(&mut self, u: usize, n: usize, wait: bool) -> Option<Option<(Vec<f64>, bool)>> {
        let Some(base) = self.shared.filter(|_| u < UNITS) else {
            return Some(None);
        };
        loop {
            let word = cell(base, 1 + u).load(Acquire);
            match word & 255 {
                DONE | ROLLED => {
                    let room = unsafe { base.add(1 + UNITS + (word >> 8) as usize) };
                    let s = unsafe { slice::from_raw_parts(room.add(1), n.min(room.read() as usize)) };
                    let all = s.iter().map(|b| f64::from_bits(*b)).collect();
                    return Some((s.len() == n).then_some((all, word & 255 == ROLLED)));
                }
                k @ 1..=250 => {
                    let Some(pid) = self.kids.get_mut(k as usize - 1) else {
                        return Some(None);
                    };
                    if *pid == 0 || unsafe { waitpid(*pid, ptr::null_mut(), 1) } != 0 {
                        *pid = 0;
                        if cell(base, 1 + u).load(Acquire) == word {
                            return Some(None);
                        }
                    } else if wait {
                        thread::sleep(Duration::from_micros(50));
                    } else {
                        return None;
                    }
                }
                _ => return Some(None),
            }
        }
    }
}

fn unit(args: &[JsValue]) -> usize {
    args.get_or_undefined(0).as_number().unwrap_or(0.) as usize
}

pub fn claim(_: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(KIN.with_borrow_mut(|k| k.claim(unit(args))).into())
}

pub fn give(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let s = match list(args.get_or_undefined(1)) {
        Some(all) => (0..all.length(cx)?)
            .map(|j| Ok(all.get(j, cx)?.as_number()))
            .collect::<JsResult<Option<Vec<f64>>>>()?,
        None => None,
    };
    KIN.with_borrow_mut(|k| k.give(unit(args), s, args.get_or_undefined(2).to_boolean()));
    Ok(JsValue::undefined())
}

pub fn take(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (n, wait) = (
        args.get_or_undefined(1).as_number().unwrap_or(0.) as usize,
        args.get_or_undefined(2).to_boolean(),
    );
    Ok(match KIN.with_borrow_mut(|k| k.take(unit(args), n, wait)) {
        Some(Some((s, rolled))) => {
            let s = JsArray::from_iter(s.into_iter().map(JsValue::from), cx);
            if rolled {
                s.set(js_string!("rolled"), true, false, cx)?;
            }
            s.into()
        }
        Some(None) => JsValue::undefined(),
        None => JsValue::null(),
    })
}

pub fn split(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(KIN.with_borrow(|k| k.due).into())
}

pub fn kid() -> bool {
    KIN.with_borrow(|k| k.me.is_some())
}

pub fn open(lone: bool) {
    KIN.set(Kin {
        free: !lone && (cfg!(test) || SERVING.load(Relaxed)),
        ..Kin::default()
    });
}

pub fn shut() -> bool {
    let k = KIN.take();
    if k.me.is_some() {
        unsafe { _exit(0) }
    }
    for pid in k.kids.into_iter().filter(|p| *p > 0) {
        unsafe {
            kill(pid, 9);
            waitpid(pid, ptr::null_mut(), 0);
        }
    }
    if let Some(base) = k.shared {
        unsafe { munmap(base, LEN) };
    }
    k.due
}
