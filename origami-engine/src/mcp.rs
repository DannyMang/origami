use crate::{Film, Preview, between, film, footprint, guide, notes::kept, wait};
use anyhow::{Context, Result, bail};
use origami_lang::{Kind, Timeline, eval, ffmpeg, load, start};
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, BufRead, Write},
    path::Path,
    process::Stdio,
};

const WIDE: f64 = 960.;

const KNOWN: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const ABOUT: &str = "Origami is a video editor where the whole edit is one JavaScript file, and this server reads that file without the app. Call get_guide before any other tool. Edit the script with your own file tools. After every edit call get_project and fix any error it reports, then call get_frame and look at the result before you say you are done. When get_project counts comments, call get_comments: they are the notes people left on the video. Nothing here changes a comment: say in your reply what you changed for each one.";

fn tools() -> Value {
    let tool = |name: &str, about: &str, takes: Value| json!({ "name": name, "description": about, "inputSchema": { "type": "object", "properties": takes } });
    json!([
        tool(
            "get_guide",
            "How to work in Origami and what the script language can do. Call this before any other Origami tool.",
            json!({ "topic": { "type": "string", "description": "Leave out for the workflow and the full list of functions. Or one of: basics, video, arranging, methods, color, motion, 3d, formats, editor, shortcuts." } }),
        ),
        tool(
            "get_project",
            "State of the project: script path, frame rate, size, duration, the script error if any, and how many comments are not done. Call it after every edit to the script.",
            json!({}),
        ),
        tool(
            "get_timeline",
            "Every clip on the timeline in seconds, with the script line it comes from. total is the length of the source file.",
            json!({}),
        ),
        tool(
            "get_frame",
            "A picture of the video at one moment. Use it to check your edits.",
            json!({ "time": { "type": "number", "description": "Seconds from the start. Leave out for the first frame." } }),
        ),
        tool(
            "get_comments",
            "The comments left on the video, each with an id, a time in seconds, a spot in the picture (x and y from the top left, in the units of .pos()), the words, whether it is done, and the clips on screen at that time with their script lines, topmost first. Each comment not done comes with its frame, the spot ringed.",
            json!({}),
        ),
    ])
}

fn shrunk(size: (u32, u32)) -> (usize, usize) {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let n = (8. * WIDE / w).ceil().clamp(1., 8.) / 8.;
    (((w * n) as usize).max(1), ((h * n) as usize).max(1))
}

pub fn still(preview: &mut Preview, tl: &Timeline, t: f64, spot: Option<(f64, f64)>) -> (Vec<u8>, usize, usize) {
    let (w, h) = shrunk(tl.size);
    let px = preview.frame(tl, t, (w, h));
    let mut rgb: Vec<u8> = px.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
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
    (rgb, w, h)
}

fn coded(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        out.extend((0..4).map(|i| {
            if i <= c.len() {
                ABC[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            }
        }));
    }
    out
}

fn picture(preview: &mut Preview, tl: &Timeline, t: f64, spot: Option<(f64, f64)>) -> Result<(Value, usize, usize)> {
    wait(tl, (t, t), |_, _| {})?;
    let (rgb, w, h) = still(preview, tl, t, spot);
    let size = format!("{w}x{h}");
    let raw = [
        "-v",
        "error",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgb24",
        "-video_size",
        &size,
        "-i",
        "-",
    ];
    let jpeg = ["-f", "image2pipe", "-c:v", "mjpeg", "-q:v", "4", "-"];
    let mut child = start(ffmpeg().args(raw).args(jpeg).stdin(Stdio::piped()).stdout(Stdio::piped()))?;
    child.stdin.take().context("ffmpeg took no picture")?.write_all(&rgb)?;
    let made = child.wait_with_output()?;
    if !made.status.success() || made.stdout.is_empty() {
        bail!("could not save the frame at {t} seconds");
    }
    Ok((
        json!({ "type": "image", "data": coded(&made.stdout), "mimeType": "image/jpeg" }),
        w,
        h,
    ))
}

fn comments(script: &Path) -> Vec<Value> {
    let text = load(&kept(script, "comments"));
    text.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn call(script: &Path, preview: &mut Preview, ask: &Value) -> Result<Value> {
    let (name, args, said) = (
        ask["name"].as_str().unwrap_or_default(),
        &ask["arguments"],
        |text: String| json!({ "type": "text", "text": text }),
    );
    if name == "get_guide" {
        let topic = args["topic"].as_str();
        return Ok(json!([said(
            guide(topic).with_context(|| format!("no such topic: {}", topic.unwrap_or_default()))?
        )]));
    }
    let (read, notes) = (eval(script, true, footprint), comments(script));
    let open = notes.iter().filter(|c| c["done"] != true);
    if name == "get_project" {
        let (tl, err) = match &read {
            Ok(tl) => (Some(tl), Value::Null),
            Err(e) => (None, json!(format!("{e:#}"))),
        };
        let state = json!({
            "script": script,
            "fps": tl.map(|t| t.fps),
            "size": tl.map(|t| t.size),
            "duration": tl.map(|t| t.duration),
            "error": err,
            "comments": open.count(),
        });
        return Ok(json!([said(state.to_string())]));
    }
    let tl = read?;
    let clip = |c: &origami_lang::Clip| json!({ "line": c.line, "kind": c.kind, "label": c.label });
    match name {
        "get_timeline" => {
            let all = tl.clips.iter().map(between).map(|c| {
                json!({
                    "line": c.line,
                    "kind": c.kind,
                    "label": c.label,
                    "src": c.src,
                    "start": c.start,
                    "end": c.end,
                    "src_in": c.src_in,
                    "speed": c.speed,
                    "reverse": c.reverse,
                    "total": c.total,
                    "track": c.z,
                })
            });
            Ok(json!([said(json!(all.collect::<Vec<_>>()).to_string())]))
        }
        "get_frame" => {
            let t = args["time"].as_f64().unwrap_or(0.);
            if !(0.0..tl.duration.max(f64::MIN_POSITIVE)).contains(&t) {
                bail!("{t} is outside the video, which is {} s long", tl.duration);
            }
            let (image, w, h) = picture(preview, &tl, t, None)?;
            let models = tl.clips.iter().filter(|c| c.kind == Kind::Model && c.start <= t && t < c.end);
            let drawn = match models.map(|c| film(&tl, c)).find(|f| !matches!(f, Film::Ready(_))) {
                None => "",
                Some(Film::Missing) => ", a 3D model is not drawn: the 3D plugin is not installed",
                Some(_) => ", a 3D model could not be drawn and shows as an outline",
            };
            Ok(json!([image, said(format!("{t} s of {} s, {w}x{h}{drawn}", tl.duration))]))
        }
        "get_comments" => {
            let on = |t: f64| {
                tl.clips
                    .iter()
                    .rev()
                    .filter(|c| c.start <= t && t < c.end)
                    .map(clip)
                    .collect::<Vec<_>>()
            };
            let all = notes.iter().map(|c| {
                let mut c = c.clone();
                c["clips"] = json!(on(c["t"].as_f64().unwrap_or(0.)));
                c
            });
            let mut out = vec![said(json!(all.collect::<Vec<_>>()).to_string())];
            for c in open {
                let (at, x, y) = (
                    c["t"].as_f64().unwrap_or(0.),
                    c["x"].as_f64().unwrap_or(0.),
                    c["y"].as_f64().unwrap_or(0.),
                );
                let t = at.clamp(0., (tl.duration - 1. / tl.fps.max(1) as f64).max(0.));
                out.push(said(format!("comment {} at {t} s, the spot ringed:", c["id"])));
                out.push(picture(preview, &tl, t, Some((x, y)))?.0);
            }
            Ok(json!(out))
        }
        _ => bail!("there is no tool {name}"),
    }
}

fn serve(script: &Path, asks: impl BufRead, mut out: impl Write) -> Result<()> {
    let mut preview = Preview::default();
    preview.wait = true;
    for line in asks.lines() {
        let ask: Value = serde_json::from_str(&line?).unwrap_or_default();
        let (id, params) = (&ask["id"], &ask["params"]);
        if id.is_null() {
            continue;
        }
        let reply = match ask["method"].as_str().unwrap_or_default() {
            "initialize" => {
                let wanted = params["protocolVersion"].as_str().unwrap_or_default();
                Ok(json!({
                    "protocolVersion": KNOWN.iter().find(|k| **k == wanted).unwrap_or(&KNOWN[0]),
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "origami", "version": env!("CARGO_PKG_VERSION") },
                    "instructions": ABOUT,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools() })),
            "tools/call" => Ok(match call(script, &mut preview, params) {
                Ok(content) => json!({ "content": content, "isError": false }),
                Err(e) => json!({ "content": [{ "type": "text", "text": format!("{e:#}") }], "isError": true }),
            }),
            _ => Err(json!({ "code": -32601, "message": "method not found" })),
        };
        let (key, body) = reply.map_or_else(|e| ("error", e), |r| ("result", r));
        writeln!(out, "{}", json!({ "jsonrpc": "2.0", "id": id, key: body }))?;
        out.flush()?;
    }
    Ok(())
}

pub fn mcp(script: &str) -> Result<()> {
    let script = fs::canonicalize(script).with_context(|| format!("{script} does not exist"))?;
    serve(&script, io::stdin().lock(), io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch};

    // a picture sent to an ai assistant is scaled down but never to nothing, even for a very wide flat video
    #[test]
    fn frames_keep_a_pixel() {
        assert_eq!(
            [shrunk((1920, 1080)), shrunk((320, 180)), shrunk((16384, 2))],
            [(960, 540), (320, 180), (2048, 1)]
        );
    }

    // an ai assistant without the app reads the guide, the project, its timeline, a frame and the comments over stdin and stdout
    #[test]
    fn agent_reads_a_script_without_the_app() {
        let dir = scratch("mcp");
        let script = dir.join("edit.js");
        fs::write(&script, "settings({ fps: 10, size: [64, 36] })\ncolor('#204060').for(2)").unwrap();
        let notes = kept(&script, "comments");
        assert!(std::env::var_os("ORIGAMI_HOME").is_some() || notes.starts_with(&*crate::tests::MINE));
        fs::create_dir_all(notes.parent().unwrap()).unwrap();
        let note = |id: u32, done: bool| json!({ "id": id, "t": 1, "x": 0.5, "y": 0.5, "text": "bluer", "done": done });
        fs::write(&notes, json!([note(1, false), note(2, true)]).to_string()).unwrap();
        let said = |asks: &[Value]| {
            let (lines, mut out) = (asks.iter().map(|a| format!("{a}\n")).collect::<String>(), vec![]);
            serve(&script, lines.as_bytes(), &mut out).unwrap();
            let replies = String::from_utf8(out).unwrap();
            replies
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).unwrap())
                .collect::<Vec<_>>()
        };
        let tool = |id: u32, name: &str, args: Value| json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } });
        let got = said(&[
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            tool(3, "get_guide", json!({})),
            tool(4, "get_guide", json!({ "topic": "color" })),
            tool(5, "get_project", json!({})),
            tool(6, "get_timeline", json!({})),
            tool(7, "get_frame", json!({ "time": 1 })),
            tool(8, "get_frame", json!({ "time": 9 })),
            tool(9, "get_comments", json!({})),
            tool(10, "paint", json!({})),
            json!({ "jsonrpc": "2.0", "id": 11, "method": "resources/list" }),
        ]);
        let text = |i: usize, n: usize| got[i]["result"]["content"][n]["text"].as_str().unwrap_or_default().to_string();
        let state = |i: usize| serde_json::from_str::<Value>(&text(i, 0)).unwrap();
        assert_eq!(
            (got.len(), &got[0]["result"]["protocolVersion"], &got[0]["id"]),
            (11, &json!("2025-03-26"), &json!(1))
        );
        assert_eq!(got[1]["result"]["tools"].as_array().unwrap().len(), 5);
        assert!(text(2, 0).contains("- `.trim(start, end)`") && text(3, 0).contains("temperature"));
        assert_eq!(
            state(4),
            json!({ "script": script, "fps": 10, "size": [64, 36], "duration": 2.0, "error": null, "comments": 1 })
        );
        assert_eq!(
            (state(5)[0]["kind"].clone(), state(5)[0]["end"].clone()),
            (json!("color"), json!(2.0))
        );
        let frame = &got[6]["result"]["content"];
        assert!(frame[0]["data"].as_str().unwrap().starts_with("/9j/") && frame[1]["text"] == "1 s of 2 s, 64x36");
        assert!(got[7]["result"]["isError"] == true && text(7, 0).contains("outside the video"));
        assert_eq!(
            (state(8)[1]["done"].clone(), state(8)[0]["clips"][0]["line"].clone()),
            (json!(true), json!(2))
        );
        assert!(text(8, 1).starts_with("comment 1 at 1 s") && got[8]["result"]["content"][2]["type"] == "image");
        assert!(got[9]["result"]["isError"] == true && got[10]["error"]["code"] == -32601);
        fs::write(&script, "color('#204060').fro(2)").unwrap();
        let broken = said(&[tool(1, "get_project", json!({})), tool(2, "get_timeline", json!({}))]);
        let state: Value = serde_json::from_str(broken[0]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(state["error"].as_str().unwrap().contains("line 1") && state["fps"].is_null() && broken[1]["result"]["isError"] == true);
    }

    // beside a dissolve a clip is listed by the cuts the script names, not by the footage it borrows, and a clip that
    // plays backwards says so
    #[test]
    fn agent_reads_cuts_and_direction() {
        let dir = scratch("mcp-cuts");
        let script = dir.join("edit.js");
        film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=4", &["-c:v", "mpeg4"]);
        let edit = "settings({ size: [64, 36] })\nconst v = video('v.mp4')\ncat(v.trim(1, 3), dissolve(), v.trim(1, 3).reverse())";
        fs::write(&script, edit).unwrap();
        let said = call(
            &script,
            &mut Preview::default(),
            &json!({ "name": "get_timeline", "arguments": {} }),
        )
        .unwrap();
        let all: Vec<Value> = serde_json::from_str(said[0]["text"].as_str().unwrap()).unwrap();
        let told = |c: &Value| ["start", "end", "src_in"].map(|k| (c[k].as_f64().unwrap() * 1000.).round());
        assert_eq!([told(&all[0]), told(&all[1])], [[0., 2000., 1000.], [2000., 4000., 1000.]]);
        assert_eq!([&all[0]["reverse"], &all[1]["reverse"]], [&json!(false), &json!(true)]);
    }

    // bytes are written as base64 with padding
    #[test]
    fn codes_bytes() {
        assert_eq!(
            [coded(b""), coded(b"f"), coded(b"fo"), coded(b"foo"), coded(b"\xff\xfe\xfd\xfc")],
            ["", "Zg==", "Zm8=", "Zm9v", "//79/A=="]
        );
    }
}
