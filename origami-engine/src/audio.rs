use crate::export::audio_args;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use origami_lang::{Timeline, ffmpeg, start};
use std::{
    collections::VecDeque,
    io::Read,
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

pub struct Player {
    _stream: cpal::Stream,
    child: Child,
    played: Arc<AtomicU64>,
    fed: Arc<AtomicU64>,
    eof: Arc<AtomicBool>,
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
        let mut child = start(
            ffmpeg()
                .args(["-v", "error"])
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null()),
        )?;
        let mut out = child.stdout.take().unwrap();
        let buf = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        let (played, fed, eof) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        thread::spawn({
            let (buf, fed, eof) = (buf.clone(), fed.clone(), eof.clone());
            move || {
                let mut b = [0; 8192];
                while Arc::strong_count(&buf) > 1 && out.read_exact(&mut b).is_ok() {
                    buf.lock()
                        .unwrap()
                        .extend(b.chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap())));
                    fed.fetch_add(b.len() as u64 / 8, Relaxed);
                    while Arc::strong_count(&buf) > 1 && buf.lock().unwrap().len() > rate.0 as usize * 2 {
                        thread::sleep(Duration::from_millis(10));
                    }
                }
                eof.store(true, Relaxed);
            }
        });
        let config = cpal::StreamConfig {
            channels: 2,
            sample_rate: rate,
            buffer_size: cpal::BufferSize::Default,
        };
        let count = played.clone();
        let stream = dev.build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let mut b = buf.lock().unwrap();
                let n = data.len().min(b.len());
                data[..n].iter_mut().zip(b.drain(..n)).for_each(|(d, s)| *d = s);
                data[n..].fill(0.);
                count.fetch_add(n as u64 / 2, Relaxed);
            },
            |_| {},
            None,
        )?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            child,
            played,
            fed,
            eof,
            rate: rate.0 as f64,
            t0: t,
            speed,
        })
    }

    pub fn time(&self) -> f64 {
        self.t0 + self.played.load(Relaxed) as f64 / self.rate * self.speed
    }

    pub fn done(&self) -> bool {
        self.eof.load(Relaxed) && self.played.load(Relaxed) >= self.fed.load(Relaxed)
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
