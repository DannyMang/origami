use crate::{
    Origami, crash,
    menu::STARTER,
    tests::{ALONE, MUTE, film, scratch},
};
use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use origami_lang::{Kind, ffprobe, output};
use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

const SILENT: [&str; 6] = ["-f", "lavfi", "-i", "anullsrc", "-t", "20"];
const MOVING: &str = "testsrc2=s=64x36:r=30:d=20";

fn tick(view: &Entity<Origami>, cx: &mut VisualTestContext) {
    let _alone = ALONE.read();
    view.update_in(cx, |o, window, cx| o.tick(window, cx));
    cx.run_until_parked();
}

fn until(view: &Entity<Origami>, cx: &mut VisualTestContext, mut ok: impl FnMut(&Origami) -> bool) -> bool {
    let from = Instant::now();
    loop {
        tick(view, cx);
        if view.update(cx, |o, _| ok(o)) {
            return true;
        }
        if from.elapsed() > Duration::from_secs(30) {
            return false;
        }
        thread::sleep(Duration::from_millis(16));
    }
}

fn loaded(view: &Entity<Origami>, cx: &mut VisualTestContext) {
    let ready = until(view, cx, |o| !o.reading && o.image.is_some() && o.tl.duration > 0.);
    assert!(ready, "the project never showed: {}", view.update(cx, |o, _| o.err.clone()));
}

pub fn launch(cx: &mut TestAppContext) -> (Entity<Origami>, &mut VisualTestContext) {
    cx.update(crate::menu::install);
    cx.add_window_view(|window, cx| {
        let app = crate::fresh(cx.focus_handle(), vec![]);
        window.focus(&app.focus);
        window.activate_window();
        app
    })
}

fn folder(name: &str) -> PathBuf {
    fs::canonicalize(scratch(&format!("basics-{name}"))).unwrap()
}

fn open<'a>(cx: &'a mut TestAppContext, dir: &Path, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
    let script = dir.join("edit.js");
    fs::write(&script, src).unwrap();
    let (view, cx) = launch(cx);
    view.update(cx, |o, cx| o.open(script, cx));
    loaded(&view, cx);
    (view, cx)
}

fn spot(view: &Entity<Origami>, cx: &mut VisualTestContext, name: &'static str, across: f32) -> Point<Pixels> {
    tick(view, cx);
    let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen"));
    point(b.left() + b.size.width * across, b.center().y)
}

fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_move(from, None, Modifiers::default());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for part in [0.5, 1.] {
        let at = point(from.x + (to.x - from.x) * part, from.y);
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
}

fn time(view: &Entity<Origami>, cx: &mut VisualTestContext) -> f64 {
    view.update(cx, |o, _| o.t)
}

fn disk(view: &Entity<Origami>, cx: &mut VisualTestContext) -> String {
    fs::read_to_string(view.update(cx, |o, _| o.script.clone())).unwrap()
}

fn plays(view: &Entity<Origami>, cx: &mut VisualTestContext, press: impl Fn(&Entity<Origami>, &mut VisualTestContext)) {
    let (from, end) = view.update(cx, |o, _| (o.t, o.end()));
    let said = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.t, o.player.is_some(), o.note.clone()));
    for _ in 0..5 {
        let began = Instant::now();
        press(view, cx);
        assert!(
            until(view, cx, |o| o.t >= from + 0.2),
            "play did not move the playhead: {:?}",
            said(cx)
        );
        let moving = time(view, cx);
        assert!(
            until(view, cx, |o| o.t >= (moving + 0.1).min(end)),
            "the playhead stalled: {:?}",
            said(cx)
        );
        press(view, cx);
        tick(view, cx);
        let stopped = time(view, cx);
        thread::sleep(Duration::from_millis(300));
        tick(view, cx);
        tick(view, cx);
        let (now, playing, _) = said(cx);
        if stopped < end && now == stopped && !playing {
            return;
        }
        let could_end = began.elapsed().as_secs_f64() >= end - from;
        assert!(could_end, "the playhead kept moving after stopping: {stopped} {:?}", said(cx));
        view.update(cx, |o, _| {
            o.player = None;
            o.seek(from);
        });
    }
    panic!("playback reached the end before it could be stopped, five times");
}

fn space(_: &Entity<Origami>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("space");
}

// pressing space on a project with a video that has sound moves the playhead forward,
// and pressing space again stops it where it is
#[gpui::test]
fn space_plays_and_stops_a_video(cx: &mut TestAppContext) {
    let dir = folder("space");
    film(&dir.join("v.mp4"), MOVING, &SILENT);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    plays(&view, cx, space);
}

// clicking the play button moves the playhead forward, and clicking it again stops it where it is
#[gpui::test]
fn the_play_button_plays_and_stops(cx: &mut TestAppContext) {
    let dir = folder("button");
    film(&dir.join("v.mp4"), MOVING, &SILENT);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    plays(&view, cx, |view, cx| {
        let at = spot(view, cx, "play", 0.5);
        click(cx, at);
    });
}

// a video with no sound in it plays and stops with space
#[gpui::test]
fn space_plays_a_video_without_sound(cx: &mut TestAppContext) {
    let dir = folder("mute");
    film(&dir.join("v.mp4"), MOVING, &[]);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    plays(&view, cx, space);
}

// a brand new project, which is only five seconds of a colour, plays and stops with space
#[gpui::test]
fn space_plays_the_starter_project(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("starter"), STARTER);
    plays(&view, cx, space);
}

// when no sound device can be opened the app says so and the playhead still moves and stops
#[gpui::test]
fn plays_without_a_sound_device(cx: &mut TestAppContext) {
    let dir = folder("deaf");
    film(&dir.join("v.mp4"), MOVING, &SILENT);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    MUTE.set(true);
    plays(&view, cx, space);
    cx.simulate_keystrokes("space");
    assert!(until(&view, cx, |o| o.t > 1.));
    assert_eq!(view.update(cx, |o, _| o.note.clone()), "no audio device");
}

// when a sound device opens, the playhead follows the sound being played and moves forward
// (this one checks nothing on a machine that has no sound output at all)
#[gpui::test]
fn plays_in_step_with_the_sound_device(cx: &mut TestAppContext) {
    if origami_engine::outputs().is_empty() {
        return;
    }
    let dir = folder("heard");
    film(&dir.join("v.mp4"), MOVING, &SILENT);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    cx.simulate_keystrokes("space");
    let heard = |o: &Origami| o.player.as_ref().is_some_and(|p| p.2.is_some());
    assert!(
        until(&view, cx, |o| heard(o) && o.t >= 0.2),
        "{}",
        view.update(cx, |o, _| o.note.clone())
    );
    let from = time(&view, cx);
    assert!(until(&view, cx, |o| heard(o) && o.t >= from + 0.2));
}

// playback stops by itself at the end with the playhead on the last frame,
// and with looping turned on it jumps back to the start and keeps playing
#[gpui::test]
fn stops_at_the_end_or_loops(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("end"), "color(\"#203040\").for(1)\n");
    cx.simulate_keystrokes("space");
    assert!(until(&view, cx, |o| o.t > 0.));
    assert!(until(&view, cx, |o| o.player.is_none()), "playback never stopped");
    assert!((time(&view, cx) - 29. / 30.).abs() < 1e-6, "stopped at {}", time(&view, cx));
    cx.simulate_keystrokes(": s e t space l o o p enter space");
    let (mut last, mut wrapped) = (0., false);
    let around = until(&view, cx, |o| {
        wrapped |= o.t < last;
        last = o.t;
        wrapped && o.t > 0. && o.player.is_some()
    });
    assert!(around, "playback did not start over: at {last}");
    cx.simulate_keystrokes("space");
}

// while a moving video plays, the picture on screen changes
#[gpui::test]
fn the_picture_changes_while_playing(cx: &mut TestAppContext) {
    let dir = folder("picture");
    film(&dir.join("v.mp4"), "testsrc2=s=320x180:r=30:d=20", &SILENT);
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    let seen = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.image.as_ref().unwrap().as_bytes(0).unwrap().to_vec());
    let first = seen(cx);
    cx.simulate_keystrokes("space");
    let drawn = |frame: i64| move |o: &Origami| o.player.is_some() && o.shown.is_some_and(|s| s.0 >= frame);
    assert!(until(&view, cx, drawn(6)), "no new picture while playing");
    let (second, at) = (seen(cx), view.update(cx, |o, _| o.shown.unwrap().0));
    assert!(until(&view, cx, drawn(at + 1)), "the picture stopped changing");
    let third = seen(cx);
    cx.simulate_keystrokes("space");
    assert!(first != second && second != third);
}

// the right and left arrow keys move the playhead one frame at a time,
// and clicking the ruler above the clips moves the playhead to that time
#[gpui::test]
fn arrows_step_and_the_ruler_seeks(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("seek"), "color(\"#203040\").for(5)\n");
    cx.simulate_keystrokes("right right right");
    assert!((time(&view, cx) - 3. / 30.).abs() < 1e-6);
    cx.simulate_keystrokes("left");
    assert!((time(&view, cx) - 2. / 30.).abs() < 1e-6);
    let at = spot(&view, cx, "ruler", 0.6);
    click(cx, at);
    assert!((time(&view, cx) - 3.).abs() <= 1. / 30., "the playhead went to {}", time(&view, cx));
}

// typing a new length into the script and pressing cmd+s saves the file and the clip changes length,
// cmd+z puts the old length back and cmd+shift+z the new one
#[gpui::test]
fn typing_saving_undo_and_redo(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("type"), "color(\"#203040\").for(5)\n");
    let long = |secs: f64| move |o: &Origami| !o.reading && o.tl.duration == secs;
    let at = spot(&view, cx, "line-1", 0.5);
    click(cx, at);
    cx.simulate_keystrokes("cmd-right left shift-left 8");
    assert_eq!(disk(&view, cx), "color(\"#203040\").for(5)\n");
    cx.simulate_keystrokes("cmd-s");
    assert_eq!(disk(&view, cx), "color(\"#203040\").for(8)\n");
    assert!(until(&view, cx, long(8.)), "the clip did not become 8 seconds");
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(disk(&view, cx), "color(\"#203040\").for(5)\n");
    assert!(until(&view, cx, long(5.)), "undo did not bring back 5 seconds");
    cx.simulate_keystrokes("cmd-shift-z");
    assert_eq!(disk(&view, cx), "color(\"#203040\").for(8)\n");
    assert!(until(&view, cx, long(8.)), "redo did not bring back 8 seconds");
}

// dragging the right edge of a clip makes it longer, and dragging its middle moves it later,
// and the script is rewritten to match both times
#[gpui::test]
fn dragging_trims_and_moves_a_clip(cx: &mut TestAppContext) {
    let src = "stack(\n  color(\"#203040\").for(6),\n  text(\"hi\").for(2),\n)\n";
    let (view, cx) = open(cx, &folder("drag"), src);
    let title = |o: &Origami| o.tl.clips.iter().find(|c| c.kind == Kind::Text).map(|c| (c.start, c.end, c.z));
    let near = |a: f64, b: f64| (a - b).abs() <= 2. / 30.;
    let name = ["clip-0", "clip-1"][view.update(cx, |o, _| title(o).unwrap().2) as usize];
    let (edge, start) = (spot(&view, cx, name, 1.), spot(&view, cx, name, 0.));
    let second = (edge.x - start.x) / 2.;
    drag(cx, point(edge.x - px(3.), edge.y), point(edge.x - px(3.) + second, edge.y));
    let longer = until(&view, cx, |o| {
        !o.reading && title(o).is_some_and(|c| near(c.0, 0.) && near(c.1, 3.))
    });
    assert!(longer && disk(&view, cx).contains("text(\"hi\").for(3"), "{}", disk(&view, cx));
    let middle = spot(&view, cx, name, 0.5);
    drag(cx, middle, point(middle.x + second * 2., middle.y));
    let later = until(&view, cx, |o| {
        !o.reading && title(o).is_some_and(|c| near(c.0, 2.) && near(c.1, 5.))
    });
    assert!(later && disk(&view, cx).contains(".shift(2"), "{}", disk(&view, cx));
}

// clicking a clip and pressing s cuts it in two at the playhead, backspace removes the selected half,
// and cmd+z brings it back
#[gpui::test]
fn split_delete_and_undo(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("split"), STARTER);
    let cuts = |o: &Origami| o.tl.clips.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>();
    let said = |cx: &mut VisualTestContext| view.update(cx, |o, _| (cuts(o), o.note.clone(), o.lines.clone()));
    let at = spot(&view, cx, "ruler", 0.4);
    click(cx, at);
    assert_eq!(time(&view, cx), 2.);
    let at = spot(&view, cx, "clip-0", 0.5);
    click(cx, at);
    cx.simulate_keystrokes("s");
    let halves = vec![(0., 2.), (2., 5.)];
    assert!(until(&view, cx, |o| !o.reading && cuts(o) == halves), "{:?}", said(cx));
    let at = spot(&view, cx, "clip-1", 0.5);
    click(cx, at);
    cx.simulate_keystrokes("backspace");
    assert!(until(&view, cx, |o| !o.reading && cuts(o) == [(0., 2.)]), "{:?}", said(cx));
    assert_eq!(disk(&view, cx).matches("color(").count(), 1);
    cx.simulate_keystrokes("cmd-z");
    assert!(until(&view, cx, |o| !o.reading && cuts(o) == halves), "{:?}", said(cx));
    assert_eq!(disk(&view, cx).matches("color(").count(), 2);
}

// cmd+shift+e opens the export dialog, and its export button writes a video file
// as long as the timeline, with a picture and sound in it
#[gpui::test]
fn exports_from_the_dialog(cx: &mut TestAppContext) {
    let _one = crate::ship::tests::ONE.lock();
    let dir = folder("export");
    let _ = fs::remove_file(crash::kept(&dir.join("edit.js"), "export"));
    let _ = fs::remove_file(crash::kept(&dir.join("edit.js"), "rounds"));
    film(
        &dir.join("v.mp4"),
        "testsrc2=s=64x36:r=30:d=2",
        &["-f", "lavfi", "-i", "anullsrc", "-t", "2"],
    );
    let (view, cx) = open(cx, &dir, "video(\"v.mp4\")\n");
    cx.simulate_keystrokes("cmd-shift-e");
    let at = spot(&view, cx, "export-go", 0.5);
    click(cx, at);
    let out = dir.join(dir.file_name().unwrap()).with_extension("mp4");
    let done = until(&view, cx, |o| o.export.is_none() && o.note.starts_with("exported "));
    assert!(done && out.is_file(), "{}", view.update(cx, |o, _| o.note.clone()));
    let side = fs::read_to_string(format!("{}.origami.json", out.display())).unwrap_or_default();
    assert!(side.contains("\"round\": 1") && side.contains("\"fps\": 30.0"), "{side}");
    let asked = [
        "-v",
        "error",
        "-show_entries",
        "format=duration:stream=codec_type",
        "-of",
        "default=nw=1",
    ];
    let told = String::from_utf8(output(ffprobe().args(asked).arg(&out)).unwrap().stdout).unwrap();
    let secs: f64 = told.lines().find_map(|l| l.strip_prefix("duration=")).unwrap().parse().unwrap();
    assert!(
        (secs - 2.).abs() < 0.1 && told.contains("codec_type=video") && told.contains("codec_type=audio"),
        "{told}"
    );
}

// cmd+n, typing a name and pressing enter makes a new project and opens it, and space plays it
#[gpui::test]
fn a_new_project_opens_and_plays(cx: &mut TestAppContext) {
    let made = crash::home().join("Movies/Origami/basics film");
    let _ = fs::remove_dir_all(&made);
    let (view, cx) = launch(cx);
    cx.simulate_keystrokes("cmd-n");
    cx.simulate_input("basics film");
    cx.simulate_keystrokes("enter");
    loaded(&view, cx);
    let script = fs::canonicalize(made.join("edit.js")).unwrap();
    assert_eq!(
        view.update(cx, |o, _| (o.script.clone(), o.tl.clips.len(), o.tl.duration)),
        (script, 1, 5.)
    );
    plays(&view, cx, space);
}

// typing :e and the name of another script in the same folder opens it and shows its clips
#[gpui::test]
fn opens_another_project_from_the_first(cx: &mut TestAppContext) {
    let dir = folder("second");
    fs::write(dir.join("other.js"), "cat(color(\"#203040\").for(1), color(\"#405060\").for(2))\n").unwrap();
    let (view, cx) = open(cx, &dir, "color(\"#203040\").for(5)\n");
    cx.simulate_keystrokes(": e space o t h e r . j s enter");
    let shown = until(&view, cx, |o| {
        !o.reading && o.script == dir.join("other.js") && o.tl.clips.len() == 2
    });
    assert!(shown, "{}", view.update(cx, |o, _| o.note.clone()));
    assert_eq!(view.update(cx, |o, _| (o.tl.duration, o.lines.len())), (3., 1));
    assert!(cx.debug_bounds("clip-0").is_some() && cx.debug_bounds("clip-1").is_some());
}

// when the Mac never answers a read of the script, the app says the file was not read instead of blaming
// the script, the last version that worked still plays, and the new one loads by itself once it is read
#[gpui::test]
fn a_read_that_never_answers_recovers(cx: &mut TestAppContext) {
    let dir = folder("stuck");
    let (view, cx) = open(cx, &dir, "color(\"#203040\").for(5)\n");
    let script = dir.join("edit.js");
    fs::write(&script, "color(\"#203040\").for(8)\n").unwrap();
    let why = "has not been read after 30 seconds: macOS may be waiting for you to allow access to its folder";
    view.update(cx, |o, cx| {
        o.mtime = fs::metadata(&script).and_then(|m| m.modified()).ok();
        let stuck = origami_lang::Error::Unread {
            name: "edit.js".into(),
            why: why.into(),
        };
        o.took(Err(stuck.into()), cx);
    });
    assert_eq!(
        view.update(cx, |o, _| (o.err.clone(), o.tl.duration)),
        (format!("edit.js {why}"), 5.)
    );
    MUTE.set(true);
    plays(&view, cx, space);
    assert!(until(&view, cx, |o| o.err.is_empty() && o.tl.duration == 8.));
}

// a script the Mac refuses to hand over is named in the message and never overwritten, and the project
// opens by itself as soon as reading it is allowed
#[gpui::test]
fn opens_a_script_once_it_may_be_read(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("sealed");
    let script = dir.join("edit.js");
    let src = "color(\"#203040\").for(5)\n";
    fs::write(&script, src).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o000)).unwrap();
    let (view, cx) = launch(cx);
    view.update(cx, |o, cx| o.open(script.clone(), cx));
    assert!(until(&view, cx, |o| !o.reading && !o.err.is_empty()));
    let shown = view.update(cx, |o, _| (o.err.clone(), o.lines.len(), o.tl.clips.len()));
    assert_eq!(shown, ("edit.js could not be read: Permission denied".into(), 0, 0));
    view.update(cx, |o, _| o.store());
    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(fs::read_to_string(&script).unwrap(), src);
    loaded(&view, cx);
    let shown = view.update(cx, |o, _| (o.err.clone(), o.lines.clone(), o.dirty, o.past.len()));
    assert_eq!(shown, (String::new(), vec![src.trim().to_string()], false, 0));
}

// opening another project closes the find bar and forgets what was being searched for
#[gpui::test]
fn another_project_closes_the_find_bar(cx: &mut TestAppContext) {
    let dir = folder("find");
    fs::write(dir.join("other.js"), "color(\"#405060\").for(2)\n").unwrap();
    let (view, cx) = open(cx, &dir, "color(\"#203040\").for(5)\n");
    cx.simulate_keystrokes("cmd-f c o l");
    let found = |o: &Origami| (o.finding.clone(), o.hits().len());
    assert_eq!(view.update(cx, |o, _| found(o)), (Some("col".into()), 1));
    view.update(cx, |o, cx| o.open(dir.join("other.js"), cx));
    assert!(until(&view, cx, |o| !o.reading && o.tl.duration == 2.));
    assert_eq!(view.update(cx, |o, _| found(o)), (None, 0));
    cx.simulate_keystrokes("cmd-f");
    assert_eq!(view.update(cx, |o, _| found(o)), (Some(String::new()), 0));
}

// the window is named after the project folder, so the Window menu lists the project and not the app
#[gpui::test]
fn the_window_is_named_after_the_project(cx: &mut TestAppContext) {
    let (dir, next) = (folder("named"), folder("renamed"));
    fs::write(next.join("edit.js"), "color(\"#405060\").for(2)\n").unwrap();
    let (view, cx) = open(cx, &dir, "color(\"#203040\").for(5)\n");
    assert_eq!(cx.window_title().as_deref(), Some("origami-basics-named-test"));
    view.update(cx, |o, cx| o.open(next.join("edit.js"), cx));
    assert!(until(&view, cx, |o| !o.reading && o.tl.duration == 2.));
    assert_eq!(cx.window_title().as_deref(), Some("origami-basics-renamed-test"));
}

// a clip's name stays readable on the timeline when the view is zoomed in and scrolled past its start
#[gpui::test]
fn a_clip_keeps_its_name_when_its_start_scrolls_away(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, &folder("label"), "text(\"hello\").for(20)\n");
    tick(&view, cx);
    let edge = cx.debug_bounds("clip-0").unwrap().left();
    let gap = cx.debug_bounds("label-0").unwrap().left() - edge;
    view.update(cx, |o, cx| {
        (o.zoom, o.pan) = (4., 10.);
        cx.notify();
    });
    tick(&view, cx);
    let (clip, label) = (cx.debug_bounds("clip-0").unwrap(), cx.debug_bounds("label-0").unwrap());
    assert!(clip.left() < edge - px(100.), "the clip did not scroll: {clip:?}");
    assert!((label.left() - edge - gap).abs() < px(1.), "{label:?} is not at {edge:?}");
}
