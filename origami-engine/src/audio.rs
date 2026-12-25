use crate::export::audio_args;
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use origami_lang::{Timeline, ffmpeg, start};
use std::{
    collections::VecDeque,
    io::{self, Read},
    path::Path,
    process::{Child, ChildStdout, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Meter {
    played: Mutex<(u64, u64, Option<Instant>)>,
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

pub struct Plan(cpal::Device, cpal::SampleRate, Vec<(Vec<String>, u64)>, f64, f64);

static OUT: Mutex<String> = Mutex::new(String::new());

pub fn output(name: &str) {
    *OUT.lock().unwrap() = name.into();
}

pub fn outputs() -> Vec<String> {
    let all = cpal::default_host().output_devices().into_iter().flatten();
    all.filter_map(|d| d.name().ok()).collect()
}

fn glide((played, last, at): (u64, u64, Option<Instant>), now: Instant, rate: f64) -> f64 {
    let since = at.map_or(0., |at| now.duration_since(at).as_secs_f64());
    (played - last) as f64 + (since * rate).min(last as f64)
}

fn feeds(tl: &Timeline, t: f64, rate: u32, speed: f64) -> Vec<(Vec<String>, u64)> {
    let all = audio_args(tl, t, rate, speed);
    let files = |a: &[String]| a.windows(2).filter(|w| w[0] == "-i").map(|w| w[1].clone()).collect::<Vec<_>>();
    let ins = files(&all);
    let lead = 1. + ins.len() as f64 / 100.;
    let near = Timeline {
        fps: tl.fps,
        size: tl.size,
        duration: tl.duration,
        clips: tl.clips.iter().filter(|c| c.start < t + (lead + 1.) * speed).cloned().collect(),
        ..Default::default()
    };
    let soon = audio_args(&near, t, rate, speed);
    match files(&soon).len() < ins.len() && ins.iter().all(|f| Path::new(f).is_file()) {
        true => vec![(soon, (lead * rate as f64) as u64 / 1024 * 8192), (all, u64::MAX)],
        false => vec![(all, u64::MAX)],
    }
}

fn spawn(args: &[String]) -> io::Result<Child> {
    start(
        ffmpeg()
            .args(["-v", "error"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )
}

fn pour(feeds: Vec<(ChildStdout, u64)>, mut take: impl FnMut(&[u8]) -> bool) {
    let (mut b, mut done) = ([0; 8192], 0);
    for (mut out, keep) in feeds {
        if io::copy(&mut (&mut out).take(done), &mut io::sink()).ok() != Some(done) {
            return;
        }
        let mut out = out.take(keep);
        while out.read_exact(&mut b).is_ok() {
            if !take(&b) {
                return;
            }
            done += b.len() as u64;
        }
    }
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
        Ok(Plan(dev, rate, feeds(tl, t, rate.0, speed), t, speed))
    }

    pub fn new(Plan(dev, rate, feeds, t, speed): Plan) -> Result<Self> {
        let (meter, (host, stop), (tell, made)) = (Arc::<Meter>::default(), mpsc::channel(), mpsc::channel());
        let own = meter.clone();
        let mut kids = vec![];
        for (args, keep) in feeds {
            match spawn(&args) {
                Ok(child) => kids.push((child, keep)),
                Err(e) => {
                    for (mut child, _) in kids {
                        let _ = (child.kill(), child.wait());
                    }
                    return Err(e.into());
                }
            }
        }
        thread::spawn(move || {
            let outs = kids.iter_mut().map(|(c, keep)| (c.stdout.take().unwrap(), *keep)).collect();
            let (stream, told) = match Self::open(dev, rate, outs, own) {
                Ok(stream) => (Some(stream), Ok(())),
                Err(e) => (None, Err(e)),
            };
            let _ = (tell.send(told), stop.recv());
            drop(stream);
            for (mut child, _) in kids {
                let _ = (child.kill(), child.wait());
            }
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

    fn open(dev: cpal::Device, rate: cpal::SampleRate, outs: Vec<(ChildStdout, u64)>, meter: Arc<Meter>) -> Result<cpal::Stream> {
        let buf = Arc::new(Mutex::new(VecDeque::<f32>::new()));
        thread::spawn({
            let (buf, meter) = (buf.clone(), meter.clone());
            move || {
                pour(outs, |b| {
                    buf.lock()
                        .unwrap()
                        .extend(b.chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap())));
                    meter.fed.fetch_add(b.len() as u64 / 8, Relaxed);
                    while Arc::strong_count(&buf) > 1 && buf.lock().unwrap().len() > rate.0 as usize * 2 {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Arc::strong_count(&buf) > 1
                });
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
                let mut played = meter.played.lock().unwrap();
                *played = (played.0 + n as u64 / 2, n as u64 / 2, Some(Instant::now()));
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
        self.t0 + glide(*self.meter.played.lock().unwrap(), Instant::now(), self.rate) / self.rate * self.speed
    }

    pub fn done(&self) -> bool {
        self.meter.eof.load(Relaxed) && self.meter.played.lock().unwrap().0 >= self.meter.fed.load(Relaxed)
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
        collections::HashSet,
        fs,
        process::{self, Command},
    };

    fn heard(step: u64, late: impl Fn(u64) -> f64, secs: f64, every: f64, mut see: impl FnMut(f64, f64, u64)) {
        let (from, mut mark, mut next) = (Instant::now(), (0, 0, None), 0);
        for i in 0..(secs / every) as u64 {
            let now = i as f64 * every;
            while (next * step) as f64 / 48000. + late(next) <= now {
                let at = from + Duration::from_secs_f64((next * step) as f64 / 48000. + late(next));
                (mark, next) = ((mark.0 + step, step, Some(at)), next + 1);
            }
            see(now, glide(mark, from + Duration::from_secs_f64(now), 48000.), mark.0);
        }
    }

    // during playback the playhead visits every frame in turn at 24, 30 and 60 fps, whatever the sound device
    #[test]
    fn clock_points_at_every_frame() {
        for (step, fps) in [512, 1024, 4096].into_iter().flat_map(|s| [24., 30., 60.].map(|f| (s, f))) {
            let mut frames = HashSet::new();
            heard(
                step,
                |_| 0.,
                10.,
                1. / 60.,
                |_, at, _| frames.extend([(at / 48000. * fps).round() as i64]),
            );
            assert!(frames.len() as f64 >= fps * 10. - 1., "{step} {fps} {}", frames.len());
        }
    }

    // the playhead never moves backwards, never jumps, and never runs ahead of the sound being heard,
    // even when the sound device is a little late
    #[test]
    fn clock_stays_with_the_sound() {
        for step in [512, 1024, 4096] {
            let stop = 58 * 48000 / step;
            let late = |n: u64| if n < stop { (n % 5) as f64 / 1000. } else { 9. };
            let (mut was, mut off) = (0., (0f64, 0f64));
            heard(step, late, 60., 0.001, |now, at, played| {
                assert!(
                    at >= was && at - was <= 48. * 5.01 && at <= played as f64,
                    "{step} {now} {was} {at} {played}"
                );
                let gap = if now < 57.9 { now * 48000. - at } else { 0. };
                (was, off) = (at, (off.0.min(gap), off.1.max(gap)));
            });
            assert!(
                off.0 > -0.01 && off.1 < 48. * 4.01 && was == (stop * step) as f64,
                "{step} {off:?} {was}"
            );
        }
    }

    // playback stays silent with a still playhead until play is pressed, then the playhead keeps moving
    // between one piece of sound handed to the device and the next, and stopping playback is instant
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
        let hands = || player.meter.played.lock().unwrap().0;
        let (from, mut seen, mut same, mut moved) = (Instant::now(), vec![], 0, 0);
        while from.elapsed() < Duration::from_millis(500) {
            let (hand, a, at) = (hands(), player.time(), Instant::now());
            while at.elapsed() < Duration::from_micros(200) {
                std::hint::spin_loop();
            }
            let b = player.time();
            if hands() == hand {
                same += 1;
                moved += (b > a) as usize;
            }
            seen.extend([a, b]);
            thread::sleep(Duration::from_millis(1));
        }
        assert!(same > 20 && moved * 4 > same * 3 && seen.is_sorted(), "{moved} of {same}");
        let from = Instant::now();
        drop(player);
        assert!(from.elapsed() < Duration::from_millis(10));
    }

    // when the sound device refuses to play, no stray background process is left running
    #[test]
    fn refused_streams_leave_no_ffmpeg_behind() {
        let dir = scratch("refused");
        film(&dir.join("a.wav"), "anullsrc=r=48000:cl=stereo", &["-t", "3"]);
        let tl = script(&dir, "sound('a.wav')");
        let dead = || {
            let all = Command::new("ps")
                .args(["-axo", "ppid=,stat=,pid=,ucomm="])
                .output()
                .unwrap()
                .stdout;
            let (all, mine) = (String::from_utf8_lossy(&all).into_owned(), format!("{} Z", process::id()));
            let rows = all.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
            rows.filter(|r| r.starts_with(&mine) && r.ends_with("ffmpeg")).collect::<Vec<_>>()
        };
        let Ok(Plan(dev, _, feeds, t, speed)) = Player::plan(&tl, 0., 1.) else {
            return;
        };
        let before = dead();
        if Player::new(Plan(dev, cpal::SampleRate(3_000_000), feeds, t, speed)).is_ok() {
            return;
        }
        thread::sleep(Duration::from_secs(1));
        let left = |_| {
            thread::sleep(Duration::from_millis(100));
            dead().iter().any(|p| !before.contains(p))
        };
        assert!(!(0..20).all(left), "before {before:?}, now {:?}", dead());
    }

    // playback starts on the sounds heard first and hands over to the whole mix sample for sample, unless a sound file is gone
    #[test]
    fn quick_starts_sound_the_same() {
        let dir = scratch("quick");
        film(&dir.join("a.wav"), "sine=f=440:r=48000", &["-t", "8", "-ac", "2"]);
        film(&dir.join("b.wav"), "sine=f=1234:r=44100", &["-t", "1"]);
        let tl = script(
            &dir,
            "stack(sound('a.wav'), sound('b.wav').at(6), sound('b.wav').at(9).fade(0.3), sound('a.wav').trim(1, 3).at(12).volume(0.5))",
        );
        for (t, rate, speed) in [(0.5, 48000, 1.), (0.5, 44100, 2.), (8.2, 48000, 0.5)] {
            let feeds = feeds(&tl, t, rate, speed);
            let (mut heard, mut whole, mut one) = (vec![], vec![], spawn(&feeds[feeds.len() - 1].0).unwrap());
            one.stdout.take().unwrap().read_to_end(&mut whole).unwrap();
            one.wait().unwrap();
            whole.truncate(whole.len() / 8192 * 8192);
            let mut kids: Vec<Child> = feeds.iter().map(|(a, _)| spawn(a).unwrap()).collect();
            let outs = kids.iter_mut().zip(&feeds).map(|(k, f)| (k.stdout.take().unwrap(), f.1));
            pour(outs.collect(), |b| {
                heard.extend_from_slice(b);
                true
            });
            for mut k in kids {
                let _ = (k.kill(), k.wait());
            }
            assert!(feeds.len() == 2 && heard.len() > 1 << 20 && heard == whole, "{t} {rate} {speed}");
        }
        fs::remove_file(dir.join("b.wav")).unwrap();
        assert_eq!(feeds(&tl, 0.5, 48000, 1.).len(), 1);
    }
}
