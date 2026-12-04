use crate::export::audio_args;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use origami_lang::{Timeline, ffmpeg, start};
use std::{
    collections::VecDeque,
    io::Read,
    process::{ChildStdout, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread,
    time::Duration,
};

#[derive(Default)]
struct Meter {
    played: AtomicU64,
    fed: AtomicU64,
    eof: AtomicBool,
    live: AtomicBool,
}

pub struct Player {
    _host: Sender<()>,
    meter: Arc<Meter>,
    rate: f64,
    t0: f64,
    speed: f64,
}

pub struct Plan(cpal::Device, cpal::SampleRate, Vec<String>, f64, f64);

static OUT: Mutex<String> = Mutex::new(String::new());

pub fn output(name: &str) {
    *OUT.lock().unwrap() = name.into();
}

pub fn outputs() -> Vec<String> {
    let all = cpal::default_host().output_devices().into_iter().flatten();
    all.filter_map(|d| d.name().ok()).collect()
}

fn device() -> Option<cpal::Device> {
    let (host, want) = (cpal::default_host(), OUT.lock().unwrap().clone());
    let named = host.output_devices().ok().filter(|_| !want.is_empty());
    let named = named.and_then(|mut all| all.find(|d| d.name().is_ok_and(|n| n == want)));
    named.or_else(|| host.default_output_device())
}

impl Player {
    pub fn warm() {
        let _ = device().map(|d| d.default_output_config());
    }

    pub fn plan(tl: &Timeline, t: f64, speed: f64) -> Result<Plan> {
        let dev = device().context("no audio device")?;
        let rate = dev.default_output_config()?.sample_rate();
        let args = audio_args(tl, t, rate.0, speed);
        Ok(Plan(dev, rate, args, t, speed))
    }

    pub fn new(Plan(dev, rate, args, t, speed): Plan) -> Result<Self> {
        let (meter, (host, stop), (tell, made)) = (Arc::<Meter>::default(), mpsc::channel(), mpsc::channel());
        let own = meter.clone();
        let mut child = start(
            ffmpeg()
                .args(["-v", "error"])
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )?;
        thread::spawn(move || {
            let (stream, told) = match Self::open(dev, rate, child.stdout.take().unwrap(), own) {
                Ok(stream) => (Some(stream), Ok(())),
                Err(e) => (None, Err(e)),
            };
            let _ = (tell.send(told), stop.recv());
            drop(stream);
            let _ = (child.kill(), child.wait());
        });
        made.recv()??;
        Ok(Self {
            _host: host,
            meter,
            rate: rate.0 as f64,
            t0: t,
            speed,
        })
    }

    fn open(dev: cpal::Device, rate: cpal::SampleRate, mut out: ChildStdout, meter: Arc<Meter>) -> Result<cpal::Stream> {
        let buf = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        thread::spawn({
            let (buf, meter) = (buf.clone(), meter.clone());
            move || {
                let mut b = [0; 8192];
                while Arc::strong_count(&buf) > 1 && out.read_exact(&mut b).is_ok() {
                    buf.lock()
                        .unwrap()
                        .extend(b.chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap())));
                    meter.fed.fetch_add(b.len() as u64 / 8, Relaxed);
                    while Arc::strong_count(&buf) > 1 && buf.lock().unwrap().len() > rate.0 as usize * 2 {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                meter.eof.store(true, Relaxed);
            }
        });
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: rate,
            buffer_size: cpal::BufferSize::Default,
        };
        let stream = dev.build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let mut b = buf.lock().unwrap();
                let n = if meter.live.load(Relaxed) { data.len().min(b.len()) } else { 0 };
                data[..n].iter_mut().zip(b.drain(..n)).for_each(|(d, s)| *d = s);
                data[n..].fill(0.);
                meter.played.fetch_add(n as u64 / 2, Relaxed);
            },
            |_| {},
            None,
        )?;
        stream.play()?;
        Ok(stream)
    }

    pub fn play(&self) {
        self.meter.live.store(true, Relaxed);
    }

    pub fn time(&self) -> f64 {
        self.t0 + self.meter.played.load(Relaxed) as f64 / self.rate * self.speed
    }

    pub fn done(&self) -> bool {
        self.meter.eof.load(Relaxed) && self.meter.played.load(Relaxed) >= self.meter.fed.load(Relaxed)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.meter.live.store(false, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, script};
    use std::{
        process::{self, Command},
        time::Instant,
    };

    // A player makes no sound and keeps its clock still until it is told to play, then plays, and letting
    // go of it returns at once instead of waiting for ffmpeg and the sound device to close.
    #[test]
    fn players_start_silent_and_let_go_at_once() {
        let dir = scratch("player");
        film(&dir.join("a.wav"), "anullsrc=r=48000:cl=stereo", &["-t", "3"]);
        let tl = script(&dir, "sound('a.wav')");
        let Ok(player) = Player::plan(&tl, 0.5, 1.).and_then(Player::new) else {
            return;
        };
        thread::sleep(Duration::from_millis(300));
        assert_eq!(player.time(), 0.5);
        player.play();
        thread::sleep(Duration::from_millis(500));
        assert!(player.time() > 0.6 && !player.done());
        let from = Instant::now();
        drop(player);
        assert!(from.elapsed() < Duration::from_millis(10));
    }

    // A player whose sound device refuses the stream ends its ffmpeg and collects it, so a failed play
    // leaves no dead ffmpeg behind for as long as the app stays open.
    #[test]
    fn refused_streams_leave_no_ffmpeg_behind() {
        let dir = scratch("refused");
        film(&dir.join("a.wav"), "anullsrc=r=48000:cl=stereo", &["-t", "3"]);
        let tl = script(&dir, "sound('a.wav')");
        let dead = || {
            let all = Command::new("ps").args(["-axo", "ppid=,stat=,pid="]).output().unwrap().stdout;
            let (all, mine) = (String::from_utf8_lossy(&all).into_owned(), format!("{} Z", process::id()));
            let rows = all.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
            rows.filter(|r| r.starts_with(&mine)).collect::<Vec<_>>()
        };
        let Ok(Plan(dev, _, args, t, speed)) = Player::plan(&tl, 0., 1.) else {
            return;
        };
        let before = dead();
        if Player::new(Plan(dev, cpal::SampleRate(3_000_000), args, t, speed)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_secs(1));
        let left = |_| {
            thread::sleep(Duration::from_millis(100));
            dead().iter().any(|p| !before.contains(p))
        };
        assert!(!(0..20).all(left));
    }
}
