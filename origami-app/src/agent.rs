use crate::{Origami, comment::Comment, complete::DEFS, menu::ARRIVED};
use base64::{Engine, engine::general_purpose::STANDARD};
use gpui::Context;
use hyper::{
    Request,
    body::{Body, Bytes, Frame, Incoming},
    http::request::Parts,
    service::{Service, service_fn},
};
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};
use origami_engine::{
    Film, Preview, look,
    notes::{self, Round, State},
};
use origami_lang::{Clip, Kind, Timeline};
use rmcp::{
    ServerHandler,
    handler::server::{common::Extension, wrapper::Parameters},
    model::{CallToolResult, ContentBlock},
    schemars, tool, tool_handler, tool_router,
    transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService, session::never::NeverSessionManager},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    pin::Pin,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU16, Ordering::Relaxed},
        mpsc,
    },
    task::{self, Poll},
    thread,
    time::{Duration, Instant},
};

unsafe extern "C" {
    fn getuid() -> u32;
    fn statfs(path: *const c_char, out: *mut [u32; 542]) -> i32;
    fn acl_get_link_np(path: *const c_char, kind: u32) -> *mut c_void;
    fn acl_get_entry(acl: *mut c_void, id: i32, entry: *mut *mut c_void) -> i32;
    fn acl_get_tag_type(entry: *mut c_void, tag: *mut u32) -> i32;
    fn acl_get_permset(entry: *mut c_void, perms: *mut *mut c_void) -> i32;
    fn acl_get_perm_np(perms: *mut c_void, perm: u32) -> i32;
    fn acl_get_qualifier(entry: *mut c_void) -> *mut c_void;
    fn acl_free(acl: *mut c_void) -> i32;
    fn mbr_uid_to_uuid(uid: u32, uuid: *mut [u8; 16]) -> i32;
}

const LOCAL: u32 = 0x1000;
const OWNERLESS: u32 = 0x200000;
const CHANGE: u32 = 1 << 2 | 1 << 4 | 1 << 5 | 1 << 6 | 1 << 8 | 1 << 10 | 1 << 12 | 1 << 13;

static PORT: AtomicU16 = AtomicU16::new(47600);
static LIVE: AtomicBool = AtomicBool::new(false);
static CALLS: Mutex<Vec<(String, &'static str, Instant)>> = Mutex::new(vec![]);
const WIDE: f64 = 960.;
const IDLE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });
const GUIDES: [(&str, &str); 10] = [
    ("basics", include_str!("../../docs/pages/01-basics.md")),
    ("video", include_str!("../../docs/pages/02-video.md")),
    ("arranging", include_str!("../../docs/pages/03-arranging.md")),
    ("methods", include_str!("../../docs/pages/04-methods.md")),
    ("color", include_str!("../../docs/pages/05-color.md")),
    ("motion", include_str!("../../docs/pages/07-motion.md")),
    ("3d", include_str!("../../docs/pages/07-space.md")),
    ("formats", include_str!("../../docs/pages/07-supported-formats.md")),
    ("editor", include_str!("../../docs/pages/06-editor.md")),
    ("shortcuts", include_str!("../../docs/pages/06-shortcuts-and-settings.md")),
];

static ASKS: Mutex<Vec<(Option<(u32, String)>, mpsc::Sender<Seen>)>> = Mutex::new(vec![]);

struct Seen {
    script: PathBuf,
    recent: Vec<PathBuf>,
    tl: Arc<Timeline>,
    t: f64,
    sel: Option<u32>,
    err: (u32, String),
    issues: Vec<(usize, String)>,
    unsaved: bool,
    rifts: usize,
    comments: Vec<Comment>,
    lost: Vec<u32>,
    base: Vec<String>,
    rounds: Vec<Round>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Topic {
    #[schemars(
        description = "Leave out for the workflow and the full list of functions. Or one of: basics, video, arranging, methods, color, motion, 3d, formats, editor, shortcuts."
    )]
    topic: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Which {
    #[schemars(description = "Path of the script the user named. Leave out to use the project that is open.")]
    project: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Moment {
    #[schemars(description = "Path of the script the user named. Leave out to use the project that is open.")]
    project: Option<String>,
    #[schemars(description = "Seconds from the start. Leave out to use the playhead.")]
    time: Option<f64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Done {
    #[schemars(description = "Path of the script the user named. Leave out to use the project that is open.")]
    project: Option<String>,
    #[schemars(description = "The comment's id from get_comments.")]
    id: u32,
    #[schemars(description = "What you changed, in a few words. The user reads it beside the comment.")]
    answer: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Noted {
    #[schemars(description = "Path of the script the user named. Leave out to use the project that is open.")]
    project: Option<String>,
    #[schemars(description = "The comment's id from get_comments.")]
    id: u32,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct Target {
    #[schemars(description = "Path of the script to open.")]
    path: String,
}

struct Agent(Arc<Mutex<Preview>>);

fn picture(preview: &Mutex<Preview>, tl: &Timeline, t: f64, spot: Option<(f64, f64)>) -> Result<(ContentBlock, usize, usize), String> {
    let (w, h) = shrunk(tl.size);
    let px = {
        let mut preview = preview.lock().unwrap();
        let px = preview.frame(tl, t, (w, h));
        preview.idle();
        px
    };
    let (mut rgb, mut jpeg): (Vec<u8>, _) = (px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect(), vec![]);
    if let Some((x, y)) = spot {
        let (x, y, r) = (x * w as f64, y * h as f64, w as f64 / 60.);
        for (i, p) in rgb.chunks_exact_mut(3).enumerate() {
            match (((i % w) as f64 - x).hypot((i / w) as f64 - y) - r).abs() {
                d if d < 1.5 => p.copy_from_slice(&[255, 0, 200]),
                d if d < 3. => p.fill(0),
                _ => {}
            }
        }
    }
    let made = JpegEncoder::new_with_quality(&mut jpeg, 80).encode(&rgb, w as u32, h as u32, ExtendedColorType::Rgb8);
    made.map_err(|e| e.to_string())?;
    Ok((ContentBlock::image(STANDARD.encode(jpeg), "image/jpeg"), w, h))
}

fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or(path.into())
}

fn granted(path: &CStr, me: &[u8; 16]) -> bool {
    let (acl, mut id, mut entry, mut any) = (unsafe { acl_get_link_np(path.as_ptr(), 0x100) }, 0, ptr::null_mut(), false);
    while !acl.is_null() && unsafe { acl_get_entry(acl, id, &mut entry) } == 0 {
        let (mut tag, mut perms) = (0, ptr::null_mut());
        any |= unsafe {
            acl_get_tag_type(entry, &mut tag) == 0
                && tag == 1
                && acl_get_permset(entry, &mut perms) == 0
                && acl_get_perm_np(perms, CHANGE) == 1
                && {
                    let who = acl_get_qualifier(entry);
                    let other = who.is_null() || *who.cast::<[u8; 16]>() != *me;
                    if !who.is_null() {
                        acl_free(who);
                    }
                    other
                }
        };
        id = -1;
    }
    if !acl.is_null() {
        unsafe { acl_free(acl) };
    }
    any
}

fn ours(path: &Path) -> Result<(), &'static str> {
    let (uid, mut me, mut disk) = (unsafe { getuid() }, [0; 16], [0; 542]);
    unsafe { mbr_uid_to_uuid(uid, &mut me) };
    for (i, p) in path.ancestors().enumerate() {
        let gone = |e: io::Error| {
            if i == 0 && e.kind() == io::ErrorKind::NotFound {
                "does not exist"
            } else {
                "cannot be read"
            }
        };
        let (m, at) = (
            fs::symlink_metadata(p).map_err(gone)?,
            CString::new(p.as_os_str().as_bytes()).unwrap_or_default(),
        );
        if unsafe { statfs(at.as_ptr(), &mut disk) } != 0 || disk[16] & (LOCAL | OWNERLESS) != LOCAL {
            return Err("is on a network share or a drive that ignores who owns files, so other accounts could change it");
        }
        let (held, shut) = (
            m.uid() == uid || i > 0 && m.uid() == 0,
            m.mode() & 0o022 == 0 || i > 0 && m.mode() & 0o1000 != 0,
        );
        if !(held && shut && !granted(&at, &me) && if i == 0 { m.is_file() } else { m.is_dir() }) {
            return Err("is not a file only your account can change");
        }
    }
    Ok(())
}

fn shrunk(size: (u32, u32)) -> (usize, usize) {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let n = (8. * WIDE / w).ceil().clamp(1., 8.) / 8.;
    (((w * n) as usize).max(1), ((h * n) as usize).max(1))
}

fn host() -> String {
    format!("127.0.0.1:{}", PORT.load(Relaxed))
}

pub fn port() -> Option<u16> {
    LIVE.load(Relaxed).then(|| PORT.load(Relaxed))
}

pub fn callers() -> Vec<(String, &'static str, u64)> {
    let mut calls = CALLS.lock().unwrap();
    calls.retain(|c| c.2.elapsed() < Duration::from_secs(60));
    calls.iter().rev().map(|c| (c.0.clone(), c.1, c.2.elapsed().as_secs())).collect()
}

fn mark(parts: &Parts, did: &'static str) {
    let agent = parts.headers.get("user-agent").and_then(|a| a.to_str().ok()).unwrap_or_default();
    let name = agent
        .split(['/', ' '])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or("agent")
        .chars()
        .take(32)
        .collect();
    let mut calls = CALLS.lock().unwrap();
    calls.retain(|c| c.0 != name);
    calls.push((name, did, Instant::now()));
    let old = calls.len().saturating_sub(8);
    calls.drain(..old);
}

#[cfg(not(test))]
pub fn asked() -> bool {
    !ASKS.lock().unwrap().is_empty()
}

fn ask(done: Option<(u32, String)>) -> Result<Seen, String> {
    let (tell, told) = mpsc::channel();
    ASKS.lock().unwrap().push((done, tell));
    told.recv_timeout(Duration::from_secs(2))
        .map_err(|_| "Origami did not answer".into())
}

fn seen(project: Option<String>) -> Result<Seen, String> {
    let seen = ask(None)?;
    let open = seen.script.display();
    match project.map(|p| real(Path::new(&p))) {
        _ if seen.script.as_os_str().is_empty() => Err("no project is open: call list_projects, then open_project".into()),
        Some(p) if p != seen.script => Err(format!("{} is not open, {open} is: call open_project first", p.display())),
        _ => Ok(seen),
    }
}

#[tool_router]
impl Agent {
    #[tool(description = "How to work in Origami and what the script language can do. Call this before any other Origami tool.")]
    async fn get_guide(&self, Extension(by): Extension<Parts>, Parameters(Topic { topic }): Parameters<Topic>) -> Result<String, String> {
        mark(&by, "read the guide");
        let Some(topic) = topic else {
            let defs = DEFS
                .iter()
                .map(|d| format!("- `{}{}({})`: {}\n", if d.method { "." } else { "" }, d.name, d.args, d.about));
            return Ok(include_str!("agent.md").chars().chain(defs.collect::<String>().chars()).collect());
        };
        let guide = GUIDES.iter().find(|g| g.0 == topic).map(|g| g.1.into());
        guide.ok_or(format!("no such topic: {topic}, use one of: {}", GUIDES.map(|g| g.0).join(", ")))
    }

    #[tool(description = "The project in Origami's front window and the ones opened recently.")]
    async fn list_projects(&self, Extension(by): Extension<Parts>) -> Result<String, String> {
        mark(&by, "listed the projects");
        let seen = ask(None)?;
        let open = Some(&seen.script).filter(|s| !s.as_os_str().is_empty());
        let recent: Vec<_> = seen.recent.iter().filter(|p| p.exists()).collect();
        Ok(json!({ "open": open, "recent": recent }).to_string())
    }

    #[tool(
        description = "Opens a script in Origami's front window in place of its project, or brings forward the window that already has it. Origami asks the user first if they have unsaved changes."
    )]
    async fn open_project(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Target { path }): Parameters<Target>,
    ) -> Result<String, String> {
        mark(&by, "asked to open a project");
        let path = real(Path::new(&path));
        if let Err(why) = ours(&path) {
            return Err(format!("{} {why}", path.display()));
        }
        let told = format!("asked Origami to open {}: call list_projects to see that it did", path.display());
        *ARRIVED.lock().unwrap() = Some(path);
        Ok(told)
    }

    #[tool(
        description = "State of the open project: script path, frame rate, size, duration, playhead, selected clip, the script error if any, warnings, how many of your changes the user is still choosing over their own, and how many comments the user left that are neither answered nor verified. Call it after every edit to the script."
    )]
    async fn get_project(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Which { project }): Parameters<Which>,
    ) -> Result<String, String> {
        mark(&by, "read the project");
        let seen = seen(project)?;
        let selected = seen.tl.clips.iter().find(|c| Some(c.z) == seen.sel);
        let state = json!({
            "script": seen.script,
            "fps": seen.tl.fps,
            "size": seen.tl.size,
            "duration": seen.tl.duration,
            "playhead": seen.t,
            "selected": selected.map(|c| json!({ "line": c.line, "kind": c.kind, "label": c.label })),
            "error": Some(&seen.err).filter(|e| !e.1.is_empty()).map(|(line, text)| json!({ "line": line, "text": text })),
            "issues": seen.issues.iter().map(|(row, text)| json!({ "line": row + 1, "text": text })).collect::<Vec<_>>(),
            "unsaved": seen.unsaved,
            "conflicts": seen.rifts,
            "comments": seen.comments.iter().filter(|c| c.state != State::Verified && c.answer.is_none()).count(),
        });
        Ok(state.to_string())
    }

    #[tool(
        description = "Every clip on the timeline in seconds, with the script line it comes from. total is the length of the source file."
    )]
    async fn get_timeline(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Which { project }): Parameters<Which>,
    ) -> Result<String, String> {
        mark(&by, "read the timeline");
        let clip = |c: &origami_lang::Clip| {
            json!({
                "line": c.line,
                "kind": c.kind,
                "label": c.label,
                "src": c.src,
                "start": c.start,
                "end": c.end,
                "src_in": c.src_in,
                "speed": c.speed,
                "total": c.total,
                "track": c.z,
            })
        };
        Ok(json!(seen(project)?.tl.clips.iter().map(clip).collect::<Vec<_>>()).to_string())
    }

    #[tool(description = "A picture of the video at one moment, as the preview shows it. Use it to check your edits.")]
    async fn get_frame(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Moment { project, time }): Parameters<Moment>,
    ) -> Result<CallToolResult, String> {
        mark(&by, "looked at a frame");
        let seen = seen(project)?;
        let (tl, t) = (seen.tl, time.unwrap_or(seen.t));
        if !(0.0..tl.duration.max(f64::MIN_POSITIVE)).contains(&t) {
            return Err(format!("{t} is outside the video, which is {} s long", tl.duration));
        }
        let models = tl.clips.iter().filter(|c| c.kind == Kind::Model && c.start <= t && t < c.end);
        let drawn = match models.map(|c| look(&tl, c, t, true, true)).find(|f| !matches!(f, Film::Ready(_))) {
            None => "",
            Some(Film::Missing) => ", a 3D model is not drawn: the 3D plugin is not installed",
            Some(Film::Failed(_)) => ", a 3D model could not be drawn and shows as an outline",
            Some(_) => ", a 3D model is still being drawn and shows as an outline: ask again in a moment",
        };
        let (image, w, h) = picture(&self.0, &tl, t, None)?;
        Ok(CallToolResult::success(vec![
            image,
            ContentBlock::text(format!("{t} s of {} s, {w}x{h}{drawn}", tl.duration)),
        ]))
    }

    #[tool(
        description = "The comments the user left on the video, each with an id, a time in seconds, a spot in the picture (x and y from the top left, in the units of .pos()), their words, its state (open, changed since the round it was written on, or verified by the user), the round it belongs to, your earlier answer if any, and the clips on screen at that time with their script lines, topmost first. A comment follows the clip it was written on: that clip comes first, marked anchored, with the line and column of the call that made it, and the time is where that moment of the clip plays now. A comment marked unplaced lost its clip: its time is the last one known. Each comment not verified comes with its frame, the spot ringed. Make each change, look at the frame, then call resolve_comment with what you changed."
    )]
    async fn get_comments(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Which { project }): Parameters<Which>,
    ) -> Result<CallToolResult, String> {
        mark(&by, "read the comments");
        let seen = seen(project)?;
        let tl = &seen.tl;
        let on = |n: &Comment| {
            let held = notes::find(n, tl).map(|f| f.0);
            let shown = tl
                .clips
                .iter()
                .rev()
                .filter(|c| c.start <= n.t && n.t < c.end && held.is_none_or(|h| h.z != c.z));
            let one = |c: &Clip| json!({ "line": c.line, "kind": c.kind, "label": c.label, "made_on_line": c.home, "column": c.col });
            let first = held.map(
                |c| json!({ "anchored": true, "line": c.line, "kind": c.kind, "label": c.label, "made_on_line": c.home, "column": c.col }),
            );
            first.into_iter().chain(shown.map(one)).collect::<Vec<_>>()
        };
        let all = seen.comments.iter().map(|c| {
            let unplaced = seen.lost.contains(&c.id);
            json!({ "id": c.id, "time": c.t, "x": c.x, "y": c.y, "text": c.text, "state": c.state, "round": c.round, "answer": c.answer, "by": c.by, "unplaced": unplaced, "clips": on(c) })
        });
        let mut out = vec![ContentBlock::text(json!(all.collect::<Vec<_>>()).to_string())];
        for c in seen.comments.iter().filter(|c| c.state != State::Verified) {
            let t = c.t.clamp(0., (tl.duration - 1. / tl.fps.max(1) as f64).max(0.));
            out.push(ContentBlock::text(format!("comment {} at {t} s, the spot ringed:", c.id)));
            out.push(picture(&self.0, tl, t, Some((c.x, c.y)))?.0);
        }
        Ok(CallToolResult::success(out))
    }

    #[tool(
        description = "Marks a comment from get_comments as answered once its change is in the script and you have looked at the frame, with a few words on what you changed. The user reads your answer beside the comment; only the user can verify it, in Origami."
    )]
    async fn resolve_comment(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Done { project, id, answer }): Parameters<Done>,
    ) -> Result<String, String> {
        mark(&by, "answered a comment");
        if !seen(project)?.comments.iter().any(|c| c.id == id) {
            return Err(format!("there is no comment {id}: call get_comments"));
        }
        let words: String = answer.unwrap_or_default().chars().filter(|c| !c.is_control()).take(400).collect();
        ask(Some((id, if words.trim().is_empty() { "answered".into() } else { words })))?;
        Ok(format!("comment {id} is marked answered: the user verifies it in Origami"))
    }

    #[tool(
        description = "For one comment: the frame it was written on, from the round (the export) it belongs to, and the frame at the same moment of its clip now, the spot ringed in both, with the lines of its clip that changed since that round. Look at both before resolve_comment."
    )]
    async fn get_comment_frames(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Noted { project, id }): Parameters<Noted>,
    ) -> Result<CallToolResult, String> {
        mark(&by, "compared a comment");
        let seen = seen(project)?;
        let (tl, c) = (&seen.tl, seen.comments.iter().find(|c| c.id == id));
        let c = c.ok_or(format!("there is no comment {id}: call get_comments"))?;
        let round = seen.rounds.iter().find(|r| Some(r.n) == c.round).or(seen.rounds.first());
        let round =
            round.ok_or("there is no round yet: Origami keeps one each time the user exports, and the earlier frame comes from it")?;
        let (was, then) =
            notes::before(c, round, &seen.base, &seen.script).map_err(|e| format!("round {} no longer runs: {e}", round.n))?;
        let told = json!({ "id": id, "state": c.state, "round": round.n, "time_then": then, "time_now": c.t, "unplaced": seen.lost.contains(&id), "lines_changed": notes::changed(c, &round.text, &seen.base, tl) });
        let now = c.t.clamp(0., (tl.duration - 1. / tl.fps.max(1) as f64).max(0.));
        Ok(CallToolResult::success(vec![
            ContentBlock::text(told.to_string()),
            ContentBlock::text(format!("round {} at {then} s:", round.n)),
            picture(&self.0, &was, then, Some((c.x, c.y)))?.0,
            ContentBlock::text(format!("now at {now} s:")),
            picture(&self.0, tl, now, Some((c.x, c.y)))?.0,
        ]))
    }

    #[tool(
        description = "The review rounds of the project, oldest first. A round is the script as it was at an export, with the notes written on that export: each note's words, state (open, changed, verified), your answer, and the lines of its clip that changed since that round."
    )]
    async fn get_rounds(
        &self,
        Extension(by): Extension<Parts>,
        Parameters(Which { project }): Parameters<Which>,
    ) -> Result<String, String> {
        mark(&by, "read the rounds");
        let seen = seen(project)?;
        let told = notes::summary(&seen.rounds, &seen.comments, &seen.base, &seen.tl);
        let note = |(n, rows): &(&Comment, Vec<u32>)| json!({ "id": n.id, "text": n.text, "state": n.state, "answer": n.answer, "lines_changed": rows });
        let round = |(r, (_, notes)): (&Round, &(u32, Vec<(&Comment, Vec<u32>)>))| json!({ "round": r.n, "name": r.name, "export": r.out, "notes": notes.iter().map(note).collect::<Vec<_>>() });
        Ok(json!(seen.rounds.iter().zip(&told).map(round).collect::<Vec<_>>()).to_string())
    }
}

#[tool_handler(
    name = "origami",
    instructions = "Origami is a video editor where the whole edit is one JavaScript file, and this server is the Origami app the user has open. Call get_guide before any other tool. Edit the script with your own file tools: Origami reloads it when it is saved. After every edit call get_project and fix any error it reports, then call get_frame and look at the result before you say you are done. When get_project counts comments, call get_comments: they are the user's notes on the video. You answer a comment with resolve_comment; only the user verifies it."
)]
impl ServerHandler for Agent {}

impl Origami {
    pub fn answer(&mut self, cx: &mut Context<Self>) {
        for (done, ask) in ASKS.lock().unwrap().drain(..) {
            if let Some((id, words)) = done {
                self.reply(id, words);
                cx.notify();
            }
            let _ = ask.send(Seen {
                script: real(&self.script),
                recent: self.recent.clone(),
                tl: self.tl.clone(),
                t: self.t,
                sel: self.sel,
                err: (self.bad, self.err.clone()),
                issues: self.issues().into_iter().map(|i| (i.row, i.text)).collect(),
                unsaved: self.dirty,
                rifts: self.rifts.len(),
                comments: self.comments.clone(),
                lost: self.lost.clone(),
                base: self.agreed.clone(),
                rounds: notes::rounds(&crate::crash::kept(&self.script, "rounds")),
            });
        }
    }
}

pub fn link() -> String {
    format!("claude mcp add --scope user --transport http origami http://{}/mcp", host())
}

struct Due(Incoming, Pin<Box<tokio::time::Sleep>>);

impl Body for Due {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(self: Pin<&mut Self>, cx: &mut task::Context) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let Due(body, due) = self.get_mut();
        match due.as_mut().poll(cx) {
            Poll::Ready(()) => Poll::Ready(Some(Err(io::ErrorKind::TimedOut.into()))),
            Poll::Pending => Pin::new(body).poll_frame(cx).map_err(io::Error::other),
        }
    }
}

pub fn serve(port: u16) {
    PORT.store(port, Relaxed);
    thread::spawn(|| {
        let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build() else {
            return;
        };
        runtime.block_on(async {
            let Ok(door) = tokio::net::TcpListener::bind(host()).await else {
                return;
            };
            LIVE.store(true, Relaxed);
            let config = StreamableHttpServerConfig::default()
                .with_legacy_session_mode(false)
                .with_json_response(true)
                .with_sse_keep_alive(None)
                .enforce_origin_validation();
            let (preview, open) = (Arc::<Mutex<Preview>>::default(), Arc::new(()));
            preview.lock().unwrap().wait = true;
            preview.lock().unwrap().once = true;
            preview.lock().unwrap().room = 1 << 26;
            let service = StreamableHttpService::new(move || Ok(Agent(preview.clone())), Arc::new(NeverSessionManager::default()), config);
            loop {
                let Ok((stream, _)) = door.accept().await else {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                if Arc::strong_count(&open) > 16 {
                    continue;
                }
                let (rmcp, held) = (TowerToHyperService::new(service.clone()), open.clone());
                let service = service_fn(move |ask: Request<Incoming>| {
                    let (head, body) = ask.into_parts();
                    rmcp.call(Request::from_parts(head, Due(body, Box::pin(tokio::time::sleep(IDLE)))))
                });
                tokio::spawn(async move {
                    let served = hyper::server::conn::http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(IDLE)
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                    drop(held);
                    served
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::{GUIDES, IDLE, Topic, callers, host, link, mark, ours, serve, shrunk};
    use crate::{Origami, comment::Comment, tests::window};
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use origami_engine::notes::State;
    use serde_json::{Value, json};
    use std::{
        fs,
        io::{self, Read, Write},
        net::TcpStream,
        os::unix::fs::PermissionsExt,
        process::Command,
        thread,
        time::{Duration, Instant},
    };

    fn post(view: &Entity<Origami>, cx: &mut VisualTestContext, body: Value, origin: &'static str) -> (Value, String) {
        let job = thread::spawn(move || {
            let url = format!("http://{}/mcp", host());
            let heads = [
                "Content-Type: application/json",
                "Accept: application/json, text/event-stream",
                origin,
            ];
            let mut curl = Command::new("/usr/bin/curl");
            curl.args([
                "-s",
                "--retry",
                "5",
                "--retry-connrefused",
                "-w",
                "\n%{http_code}",
                "-d",
                &body.to_string(),
                &url,
            ]);
            String::from_utf8(curl.args(heads.iter().flat_map(|h| ["-H", h])).output().unwrap().stdout).unwrap()
        });
        while !job.is_finished() {
            view.update(cx, |o, cx| o.answer(cx));
            thread::yield_now();
        }
        let out = job.join().unwrap();
        let (body, code) = out.rsplit_once('\n').unwrap();
        (serde_json::from_str::<Value>(body).unwrap_or_default(), code.to_string())
    }

    fn connect(view: &Entity<Origami>, cx: &mut VisualTestContext) -> String {
        cx.dispatch_action(crate::menu::Connect);
        cx.run_until_parked();
        view.update(cx, |o, _| o.note.split(':').next().unwrap_or_default().to_string())
    }

    // a picture sent to an ai assistant is scaled down but never to nothing, even for a very wide flat video
    #[test]
    fn frames_keep_a_pixel() {
        assert_eq!(
            [shrunk((1920, 1080)), shrunk((320, 180)), shrunk((16384, 2))],
            [(960, 540), (320, 180), (2048, 1)]
        );
    }

    // the setup command connects the assistant in every folder, and every guide page is named wherever an assistant looks for topics
    #[test]
    fn names_every_guide() {
        assert!(link().starts_with("claude mcp add --scope user "));
        let topics = GUIDES.map(|g| g.0).join(", ");
        let schema = serde_json::to_string(&rmcp::schemars::schema_for!(Topic)).unwrap();
        assert!(schema.contains(&topics) && include_str!("agent.md").contains(&topics));
    }

    // an ai assistant connected to the app reads the open project, its timeline, frames and comments, while web pages (by origin or a site
    // name pointed here), files another account could change, floods, oversized or garbled requests and stalled connections are refused
    #[gpui::test]
    fn agent_reads_the_open_project(cx: &mut TestAppContext) {
        cx.update(crate::menu::install);
        let (view, cx) = window(cx, "agent", "color(\"#ff0000\").for(2)\n");
        let script = view.update(cx, |o, _| {
            let said = |id, t, done| {
                let mut c = Comment::new(id, t, (0.25, 0.5), "brighter".into());
                c.state = if done { State::Verified } else { State::Open };
                c
            };
            o.comments = vec![said(1, 1., false), said(2, 1.5, true)];
            let _ = fs::remove_file(crate::crash::kept(&o.script, "rounds"));
            o.agreed = o.lines.clone();
            o.round("/out/first.mp4");
            o.script.canonicalize().unwrap()
        });
        assert_eq!(connect(&view, cx), "no agent can connect");
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        serve(free);
        let mut call = |name: &str, args: Value| {
            let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
            let (mut said, code) = post(&view, cx, ask, "X-None: 1");
            assert!(!said["result"].is_null(), "{name} got {code} {said}");
            said["result"].take()
        };
        let text = |v: &Value| v["content"][0]["text"].as_str().unwrap_or_default().to_string();
        let guide = text(&call("get_guide", json!({})));
        assert!(guide.contains("# Working in Origami") && guide.contains("- `.trim(") && guide.contains("- `video(path)`"));
        assert!(text(&call("get_guide", json!({ "topic": "color" }))).starts_with("# Color"));
        assert!(text(&call("get_guide", json!({ "topic": "3d" }))).contains("shutter"));
        assert_eq!(call("get_guide", json!({ "topic": "none" }))["isError"], true);
        assert!(text(&call("get_guide", json!({ "topic": "none" }))).ends_with("motion, 3d, formats, editor, shortcuts"));
        let open: Value = serde_json::from_str(&text(&call("list_projects", json!({})))).unwrap();
        assert_eq!(open["open"], script.to_str().unwrap());
        let state: Value = serde_json::from_str(&text(&call("get_project", json!({})))).unwrap();
        assert_eq!(
            (
                &state["duration"],
                &state["playhead"],
                &state["error"],
                &state["unsaved"],
                &state["comments"]
            ),
            (&json!(2.0), &json!(0.0), &json!(null), &json!(false), &json!(1))
        );
        let clips: Value = serde_json::from_str(&text(&call("get_timeline", json!({ "project": script })))).unwrap();
        assert_eq!(
            (&clips[0]["line"], &clips[0]["kind"], &clips[0]["end"]),
            (&json!(1), &json!("color"), &json!(2.0))
        );
        let frame = call("get_frame", json!({ "time": 1 }));
        assert_eq!(
            (&frame["content"][0]["type"], &frame["content"][0]["mimeType"]),
            (&json!("image"), &json!("image/jpeg"))
        );
        assert!(frame["content"][0]["data"].as_str().unwrap().len() > 500);
        assert_eq!(call("get_frame", json!({ "time": 9 }))["isError"], true);
        let notes = call("get_comments", json!({}));
        let listed: Value = serde_json::from_str(&text(&notes)).unwrap();
        assert_eq!(
            (
                &listed[0]["id"],
                &listed[0]["text"],
                &listed[0]["clips"][0]["line"],
                &listed[1]["state"]
            ),
            (&json!(1), &json!("brighter"), &json!(1), &json!("verified"))
        );
        assert_eq!(notes["content"].as_array().unwrap().len(), 3);
        let jpeg = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            notes["content"][2]["data"].as_str().unwrap(),
        );
        let seen = image::load_from_memory(&jpeg.unwrap()).unwrap().to_rgb8();
        let (w, h) = seen.dimensions();
        let ring = seen.get_pixel(w / 4 + w / 60, h / 2);
        assert!(ring[2] > 120 && seen.get_pixel(w / 4, h / 2)[2] < 60, "{ring:?}");
        assert_eq!(call("resolve_comment", json!({ "id": 9 }))["isError"], true);
        let answered = "comment 1 is marked answered: the user verifies it in Origami";
        assert_eq!(
            text(&call("resolve_comment", json!({ "id": 1, "answer": "raised the red" }))),
            answered
        );
        let state: Value = serde_json::from_str(&text(&call("get_project", json!({})))).unwrap();
        assert_eq!(state["comments"], 0);
        let kept: Value = serde_json::from_str(&text(&call("get_comments", json!({})))).unwrap();
        assert_eq!((&kept[0]["state"], &kept[0]["answer"]), (&json!("open"), &json!("raised the red")));
        assert_eq!(call("get_comment_frames", json!({ "id": 9 }))["isError"], true);
        let both = call("get_comment_frames", json!({ "id": 1 }));
        let told: Value = serde_json::from_str(&text(&both)).unwrap();
        assert_eq!(
            (&told["round"], &told["time_then"], &told["state"]),
            (&json!(1), &json!(1.0), &json!("open"))
        );
        assert_eq!(
            (both["content"].as_array().unwrap().len(), &both["content"][4]["type"]),
            (5, &json!("image"))
        );
        let rounds: Value = serde_json::from_str(&text(&call("get_rounds", json!({})))).unwrap();
        assert_eq!(
            (&rounds[0]["round"], &rounds[0]["name"], &rounds[0]["notes"]),
            (&json!(1), &json!("first.mp4"), &json!([]))
        );
        assert_eq!(call("get_project", json!({ "project": "/no/such.js" }))["isError"], true);
        assert_eq!(
            text(&call("open_project", json!({ "path": "/no/such.js" }))),
            "/no/such.js does not exist"
        );
        assert_eq!(call("open_project", json!({ "path": "/etc/hosts" }))["isError"], true);
        let me = String::from_utf8(Command::new("/usr/bin/id").arg("-un").output().unwrap().stdout).unwrap();
        let [shared, listed, staff, own, locked] =
            ["shared", "listed", "staff", "own", "locked"].map(|n| script.with_file_name(format!("origami-{n}-test")));
        let loose = script.with_file_name("origami-loose-test.js");
        for dir in [&shared, &listed, &staff, &own, &locked] {
            let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o755));
            let _ = fs::remove_dir_all(dir);
            fs::create_dir(dir).unwrap();
            fs::write(dir.join("edit.js"), "").unwrap();
        }
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o777)).unwrap();
        for (dir, who) in [
            (&listed, "everyone"),
            (&staff, "group:staff"),
            (&own, &*format!("user:{}", me.trim())),
        ] {
            let rule = format!("{who} allow add_file,delete_child");
            assert!(Command::new("/bin/chmod").args(["+a", &rule]).arg(dir).status().unwrap().success());
        }
        fs::set_permissions(&locked, fs::Permissions::from_mode(0)).unwrap();
        fs::write(&loose, "").unwrap();
        fs::set_permissions(&loose, fs::Permissions::from_mode(0o666)).unwrap();
        for path in [shared.join("edit.js"), listed.join("edit.js"), staff.join("edit.js"), loose.clone()] {
            assert_eq!(call("open_project", json!({ "path": path }))["isError"], true, "{}", path.display());
        }
        let shut = locked.join("edit.js");
        assert_eq!(
            text(&call("open_project", json!({ "path": shut }))),
            format!("{} cannot be read", shut.display())
        );
        assert_eq!((ours(&script), ours(&own.join("edit.js"))), (Ok(()), Ok(())));
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        for dir in [&shared, &listed, &staff, &own, &locked] {
            fs::remove_dir_all(dir).unwrap();
        }
        fs::remove_file(loose).unwrap();
        assert_eq!(
            callers().first().map(|c| (c.0.as_str(), c.1)),
            Some(("curl", "asked to open a project"))
        );
        let mut by = hyper::http::Request::new(()).into_parts().0;
        for i in 0..20 {
            by.headers
                .insert("user-agent", format!("{i}{}", "x".repeat(1 << 16)).parse().unwrap());
            mark(&by, "read the guide");
        }
        let kept = callers();
        assert!(kept.len() == 8 && kept.iter().all(|c| c.0.len() == 32));
        assert_eq!(connect(&view, cx), "copied");
        let list = post(&view, cx, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), "X-None: 1").0;
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 10);
        for page in ["Origin: https://example.com", "Origin: null", "Host: rebind.example"] {
            assert_eq!(
                post(&view, cx, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), page).1,
                "403"
            );
        }
        let crowd: Vec<_> = (0..40).flat_map(|_| TcpStream::connect(host())).collect();
        crowd.iter().for_each(|s| s.set_nonblocking(true).unwrap());
        let shut = || crowd.iter().filter(|s| matches!(s.peek(&mut [0]), Ok(0))).count();
        let start = Instant::now();
        while shut() < 24 && start.elapsed() < Duration::from_secs(5) {
            thread::yield_now();
        }
        assert!(crowd.len() == 40 && shut() >= 24 && start.elapsed() < IDLE, "{}", shut());
        while shut() < 40 && start.elapsed() < Duration::from_secs(5) {
            thread::yield_now();
        }
        assert_eq!(shut(), 40);
        let list = post(&view, cx, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }), "X-None: 1").0;
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 10);
        let ask = |more: &str| {
            let heads = "Content-Type: application/json\r\nAccept: application/json, text/event-stream";
            format!("POST /mcp HTTP/1.1\r\nHost: {}\r\n{heads}\r\n{more}\r\n\r\n", host()).into_bytes()
        };
        let answer = |s: &mut TcpStream| {
            let mut said = vec![];
            let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
            let _ = s.read_to_end(&mut said);
            String::from_utf8_lossy(&said).into_owned()
        };
        let mut slow = TcpStream::connect(host()).unwrap();
        slow.write_all(&ask("Content-Length: 64")).unwrap();
        slow.set_read_timeout(Some(Duration::from_millis(250))).unwrap();
        let waiting = |r: &io::Result<usize>| {
            r.as_ref()
                .is_err_and(|e| matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut))
        };
        let (start, mut got) = (Instant::now(), slow.read(&mut [0]));
        while waiting(&got) && start.elapsed() < Duration::from_secs(4) {
            let _ = slow.write_all(b" ");
            got = slow.read(&mut [0]);
        }
        assert!(!waiting(&got) && start.elapsed() < IDLE * 3, "{got:?} {:?}", start.elapsed());
        let odd = [
            &br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"x":""#[..],
            &[0xff, 0xfe],
            br#""}}"#,
        ]
        .concat();
        let mut bad = TcpStream::connect(host()).unwrap();
        bad.write_all(&[ask(&format!("Content-Length: {}\r\nConnection: close", odd.len())), odd].concat())
            .unwrap();
        let said = answer(&mut bad);
        assert!(said.starts_with("HTTP/1.1 400") && said.contains("Parse error"), "{said}");
        let mut big = TcpStream::connect(host()).unwrap();
        big.write_all(&ask("Content-Length: 67108864")).unwrap();
        big.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
        let sent = (0..1024).take_while(|_| big.write_all(&[b' '; 1 << 16]).is_ok()).count();
        let said = answer(&mut big);
        assert!(sent < 256 && said.starts_with("HTTP/1.1 413"), "{sent} {said}");
    }
}
