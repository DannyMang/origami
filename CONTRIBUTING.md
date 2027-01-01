# Contributing to Origami

Origami is a programmatic video editor: you describe an edit in a small JavaScript script, and the app previews and exports it.
This file maps the project for people and coding agents.

## Sending changes

Report a bug with the [issue form](https://github.com/DannyMang/origami/issues/new/choose). Pull requests are welcome. For anything larger than a small fix, open an issue first so the change can be agreed on before you write it. What you contribute is licensed under GPL-3.0-only, the same as the project.

## Layout

Four Rust crates sit side by side. Each has its own `Cargo.toml` and `Cargo.lock`. There is no workspace.
The later crates depend on the earlier ones by relative path.

| Crate | What it does | Depends on |
| --- | --- | --- |
| `origami-lang` | Runs the script and returns a `Timeline` | nothing local |
| `origami-engine` | Preview frames, audio playback, ffmpeg export, the `origami` CLI | `origami-lang` |
| `origami-app` | The desktop app (GPUI) | both |
| `origami-3d` | The 3D plugin that draws `model` clips into films. Built by `./plugin.sh` and downloaded by the app from Settings, under Plugins; not part of the app | nothing local |

`docs` holds the guide and language reference and `origami-site` the landing page (Next.js); together they are the site at https://origami.video, and `docs/README.md` explains how to build and deploy it.

## How data flows

1. `origami_lang::eval(script)` runs the user's script in Boa with `prelude.js` loaded and returns a `Timeline`: fps, size, duration and a flat list of `Clip`s with absolute start and end times.
2. `origami-engine` turns a `Timeline` into pixels and sound. `Preview::frame(&timeline, t)` composites one preview frame, `Player` plays audio, `render` exports through ffmpeg.
3. `origami-app` watches the script file, re-evaluates it when it changes, and draws the preview, timeline and code pane. Mouse edits in the app rewrite the script text and save it; the file is always the source of truth.

## Where things live

### origami-lang/src

| File | Contents |
| --- | --- |
| `lib.rs` | `eval`, media probing and `origami.lock` |
| `ir.rs` | `Clip`, `Timeline` and the other types a script turns into |
| `prelude.js` | The script API: `video`, `sound`, `text`, `cat`, `stack` and every clip method |
| `disk.rs` | `save` and `load`: whole-file saves that never cut a script short |
| `grade.rs` | Colour grade types carried on a clip |
| `error.rs` | Errors a script author can fix, each with the script line |
| `kin.rs` | Shares working out animated values between copies of the program, one per core |
| `sites.rs` | Finds the script line each clip and call comes from |
| `trust.rs` | Checks that the 3D plugin is signed by the team that signed the app |
| `tool.rs` | Finds `ffmpeg` and `ffprobe`: next to the program, then `PATH`, then the usual Homebrew and MacPorts folders |
| `picture.rs` | Reads HEIC, AVIF, JPEG XL, WebP and rotated JPEG pictures with macOS ImageIO, in a copy of the program started for each picture so a bad file cannot crash the app |

### origami-engine/src

| File | Contents |
| --- | --- |
| `preview.rs` | Frame compositing, ffmpeg decoders, frame cache, thumbnails, waveform peaks |
| `audio.rs` | `Player`: ffmpeg audio mix played through cpal |
| `export.rs` | ffmpeg filter graph for export and for preview audio |
| `pixels.rs` | Drawing one layer onto the frame: scaled, turned, blended, nudged |
| `place.rs` | Where and when a clip shows: size, position, fades |
| `timing.rs` | Which source frame a timeline frame shows, and where a clip can be split without changing any |
| `grade.rs`, `lut.rs` | Colour pipeline baked to a 3D LUT, `.cube` reading and writing, vignette mask |
| `text.rs` | Text rasterising |
| `shape.rs` | Rasterising `rect`, `line` and `path`, and a path's outline |
| `space.rs` | 3D: a clip's pose, the camera and its views |
| `cast.rs` | Drawing a clip in 3D: perspective, depth sorting pixel by pixel, depth of field |
| `model.rs` | `model` clips: starting the 3D plugin, its films, shadows from lights |
| `shade.rs` | Lights and the shadows they throw on flat clips |
| `fx.rs` | Effects on a layer's pixels: `lens`, `blur`, `levels`, `noise`, `fractal`, `roughen`, `displace` |
| `memo.rs` | What ffmpeg said about each media file, kept between launches in `~/Library/Caches/Origami/media.json` |
| `mic.rs` | `Mic`: records an input device to a WAV file through cpal |
| `lib.rs` | The names the crate exports and helpers shared by its tests |
| `cli.rs` | `origami render`, `origami frame` and `origami ir` commands; `main.rs` only calls it |

### origami-app/src

| File | Contents |
| --- | --- |
| `main.rs` | The `Origami` state struct, the 60 Hz `tick`, script loading, preview frame requests. Started under the name `origami`, it runs the engine's command-line tool instead of the app: in the bundle `origami` is a link to `origami-app` |
| `view.rs` | All rendering: preview stage, timeline, code pane, status bar, launch screen |
| `mouse.rs` | Scrub, clip drag and trim, zoom, pane resize, opening a script |
| `windows.rs` | One window per project: opening, finding and raising them, and the list of projects |
| `menu.rs` | Menu bar, its actions and key bindings, New/Open/Open Recent, files opened from Finder, quitting |
| `keys.rs` | Key handling, vim mode, `:` commands, script rewrites |
| `input.rs` | Text typed through macOS input methods, such as accents and Japanese |
| `edit.rs` | Code pane text editing, selection, undo and redo |
| `complete.rs` | Autocomplete and the list of script functions (`DEFS`) |
| `merge.rs` | Three-way merge of unsaved code with a script changed on disk, and accepting one side of each conflict |
| `agent.rs` | The MCP server a coding agent connects to while the app is open: its tools, and `agent.md`, the guide it hands the agent |
| `knob.rs` | Sliders, colour wheel and curve editor for numbers in the script |
| `lint.rs` | Inline warnings and hover tips |
| `warn.rs` | Finds loops and functions that can never end |
| `site.rs` | Finds a clip's place in the script, to rewrite its timing |
| `land.rs` | Files dropped on the window: which kinds are taken and where they land |
| `fold.rs`, `search.rs` | Code folding and find |
| `shelf.rs` | History store: a version of the script on every save, written off the main thread to `~/Library/Application Support/Origami/history` under a name made from the script's path, thinning and the line diff |
| `saves.rs` | History panel: the list, the diff against the code on screen and restore |
| `pulse.rs` | Opt-in anonymous usage and crash reports: the question, the stored answer and install id, the events, the crash scrubber |
| `begin.rs` | New project dialog: the name, the folder list and the starter `edit.js` |
| `clip.rs` | Clip actions that rewrite the script: split, cut, copy, paste, duplicate, and the right-click menu |
| `stage.rs` | The picture in the preview: where it sits, which clip is under the pointer, dragging a clip to move it, the selection box and motion path |
| `full.rs` | Full-screen preview and its bar |
| `pen.rs` | Type tool: a click on the picture adds a `text` |
| `oblong.rs` | Rectangle tool: a drag in the picture adds a `rect` |
| `quill.rs` | Pen tool: clicks on the picture write a `path`; outlining a named shape |
| `words.rs` | Editing the words of a text or caption on the picture |
| `motion.rs` | Reading and rewriting keys, eases and connections in the script, and the property rows built from them |
| `scene.rs` | Motion tab: clip and property rows, key diamonds, the font list, connecting by drag |
| `graph.rs` | Graph Editor: a clip's animated properties as curves, and the box for one key |
| `web.rs` | Graph tab: a box per clip and a line from each source to its follower |
| `peek.rs` | The small player opened by a triple-click on a line that uses a video or sound |
| `voice.rs` | Voiceover: recording a take, picking the input, adding the take to the script |
| `tune.rs` | The preview quality row, which rewrites `preview` in `settings(...)` |
| `ship.rs` | Export dialog: where to save, resolution, format, quality, range, and starting the export |
| `comment.rs` | Comments pinned to the picture for an agent: the tool, the list, and where they are kept |
| `settings.rs`, `prefs.rs` | The settings page, and the stored settings and shortcuts in `settings.json` |
| `plug.rs` | The 3D plugin: its feed at `https://origami.video/plugins/3d.json`, download, SHA-256 and signature check, and removal |
| `feel.rs` | How controls move and respond: timings, hover and press, shared by every button, switch and menu |
| `release.rs` | Update check: fetches `https://origami.video/latest.json` and compares versions |
| `crash.rs` | Panic hook: saves unsaved code to `~/Library/Application Support/Origami/recovered`, under a name made from the script's path; a quit that could not ask saves it there too |
| `journal.rs` | The log in `~/Library/Logs/Origami/origami.log`, and the Report a Bug email |
| `basics.rs` | Tests of the app's basic actions, run without a window on screen |

## Build, run, test

You need macOS, Rust (edition 2024), and `ffmpeg` and `ffprobe` on your PATH. Only the app that `./bundle.sh` builds carries its own ffmpeg: `cargo run` and the tests use the one on your PATH, such as Homebrew's, and pass with either.

```
cargo run --release --manifest-path origami-app/Cargo.toml -- path/to/edit.js
cargo run --release --manifest-path origami-engine/Cargo.toml -- render path/to/edit.js out.mp4
cargo test --manifest-path origami-lang/Cargo.toml
```

- Running the app with no argument opens the launch screen.
- Run `cargo test` and `cargo fmt` in each crate you touch. A build must produce zero warnings.
- The AV1 films in `origami-engine/tests/av1` are kept in the repository because the included ffmpeg cannot make them. They were encoded once with Homebrew's ffmpeg (libsvtav1) and, for the 4:4:4 one, aomenc.
- Set `ORIGAMI_NO_UPDATE_CHECK` (any value) to stop the app checking for a newer version, at startup and from the menu.
- A build from source sends no usage or crash reports and never asks to, unless `ORIGAMI_POSTHOG_KEY` is set when it is compiled; `./bundle.sh` reads it from a gitignored `.env` at the repo root when that file exists.

### Building the app

`./bundle.sh` builds `dist/Origami.app` and `dist/Origami.dmg`, with `LICENSE`, `THIRD-PARTY.md` and the icon `Origami.icns` in the app's Resources. Both ways of signing use the hardened runtime and `origami.entitlements`:

- Without `SIGN_ID` the app is signed ad-hoc. It runs on any Apple silicon Mac once its owner allows it in Privacy & Security.
- `SIGN_ID="Developer ID Application: …"` with `NOTARY_PROFILE=<notarytool keychain profile>` signs with that identity, notarises and staples.

### The included ffmpeg

`./bundle.sh` first runs `./ffmpeg.sh`. It takes a few minutes the first time, and nothing after that until a version, a checksum or the flags in the script change.

1. It downloads the FFmpeg release named at its top from ffmpeg.org, and the dav1d AV1 decoder from videolan.org. It refuses either unless it has the SHA-256 written in the script.
2. It builds `ffmpeg` and `ffprobe` for Apple silicon, with dav1d compiled in as the only outside library. They are under the LGPL and link only to macOS itself.
3. The two share nearly all their code, so it links them into one program that runs as ffprobe when it is started under that name. `ffprobe` is a link to `ffmpeg`.
4. It keeps the program, its link, the two source files and the lines they were built with in the git-ignored `ffmpeg` folder.

`./bundle.sh` puts the program and the link into the app next to `origami-app`, and copies the source files to `dist` beside the dmg.

To move to another FFmpeg release, change `VERSION` and `SHA256` in `ffmpeg.sh` and the ffmpeg paragraph of `THIRD-PARTY.md`, which `./bundle.sh` checks against what was built.

dav1d's own build needs meson, which nothing else here does. `ffmpeg.sh` compiles it with clang alone, from three things written out by hand. To move to another dav1d release, change `DAV1D`, `DAV1D_SHA256` and the dav1d paragraph of `THIRD-PARTY.md`, then check those three against the new source:

| Written by hand | Check it against |
| --- | --- |
| The lists of files | `src/meson.build`: the plain files, the `_tmpl` files compiled once for 8 and once for 16 bits, and the `arm/64` assembly. A file missing from the lists stops the build when ffmpeg is linked |
| The compiler flags | The release defaults in `meson.build` |
| `config.h` | The one `meson setup build` writes on an Apple silicon Mac. Without meson, each `cdata.set` in `meson.build`, running its compiler checks by hand |

### Third-party notices

Update `THIRD-PARTY.md` when a `Cargo.lock` gains or changes a crate.

## Release

Building a version and shipping it are two steps, and nothing reaches GitHub or origami.video until the second.

1. Give the changelog a heading `## <version> (not yet released)` above the newest one, with the changes under it, and commit.
2. `SIGN_ID="Developer ID Application: …" NOTARY_PROFILE=<notarytool keychain profile> ./release.sh <version>` checks the tree and that `docs/bun.lockb` still installs as it is, as every upload and the site deploy need, sets the version in the three `Cargo.toml` and `Cargo.lock` files and `latest.json`, dates the changelog heading, runs the tests and `./bundle.sh` with the dependency versions in the lock files (a lock file that no longer matches its `Cargo.toml` stops the build), then checks the image with `./image.sh check`: Gatekeeper accepts it, the notarisation ticket is stapled, the app's signature holds and comes from a team whose Developer ID is in this Mac's keychain, `origami` and `ffprobe` are the links they should be, and the `origami` inside renders a one-second film. It stops without both variables; `--adhoc` makes an unsigned test build that cannot be published. `--dry-run` runs every check that changes nothing.
3. Read `dist/notes.md`, `git diff` and the commits the build lists as not on GitHub yet: publishing pushes them.
4. `./release.sh publish <version>` ships it, in this order: commits and tags, pushes `main` and the tag, makes the GitHub release with the dmg and FFmpeg's and dav1d's source files as FFmpeg's licence asks, stores the dmg at `https://origami.video/Origami-<version>.dmg` and puts it at `Origami.dmg`, and deploys the site with the new `latest.json`, which is what tells installed apps. It refuses when `dist/Origami.dmg` is not the image the build made, when `main` or the tree differs in any way from what the build left (a reworded changelog too, since `dist/notes.md` was made from it: discard the build's changes, reword it and build again), when the tree holds new files, when `docs/bun.lockb` no longer installs as it is, or when origami.video already offers a newer version, all before it writes anything. It stops at the first failure and can be run again: it skips what is done, and stops if a file already on the GitHub release differs from the one in `dist`, because a published file is never replaced. `--dry-run` prints the steps. It pushes to `main` directly, so with a rule against that, merge the release commit first and run it again.

`./image.sh publish <dmg>` is the only thing that uploads a disk image. It refuses unless the image passes the checks above, holds the version `latest.json` names, and that version's tag is part of the branch. A stored `Origami-<version>.dmg` is never replaced. The site deploy (`docs/README.md`) never touches the image.

The 3D plugin ships apart from the app: `SIGN_ID="Developer ID Application: …" ./plugin.sh` builds it, signs it with that identity under the name `video.origami.app.3d` and writes its feed into `dist`, and without `SIGN_ID` makes an unsigned test build. `SIGN_ID=… ./plugin.sh publish` uploads the plugin and then the feed, refusing when the plugin is not signed by the team of `SIGN_ID`, when the feed's SHA-256 is not the plugin's, when that version is already stored with other contents, or when the version is lower than the one in the live `https://origami.video/plugins/3d.json`, which would offer an older plugin to everyone; `--allow-version-downgrade` forces that last one. Publishing the live version again uploads the same feed. `--dry-run` prints the uploads. An app signed with a Developer ID installs and runs only a plugin signed by its own team, which it reads from its own signature; a build without a team checks the SHA-256 alone.

A new plugin version starts with its `version` in `origami-3d/Cargo.toml`; `./plugin.sh` sets the same version in `origami-3d/Cargo.lock`, and both are committed.

To tell older versions they should update, add `"minimum": "<oldest supported version>"` to `latest.json`: a version below it says so in an alert each time it opens, with Download and Later, and keeps working.

### Taking a release back

`./rollback.sh <last good version>` withdraws the version `latest.json` names. It downloads the stored image of the good version and checks it like a new one, except that instead of coming from a team whose Developer ID is in this Mac's keychain it must be, byte for byte, the `Origami.dmg` of that version's GitHub release, so any Mac signed in to gh and wrangler can run it. It then sets `latest.json` back to that version with the bad one under `"withdrawn"`, commits that, puts the good image at `Origami.dmg`, marks the good GitHub release as Latest and the bad one as a withdrawn pre-release without its dmg (a release GitHub keeps immutable keeps its dmg), deploys the site and pushes `main`. It can be run again after a failure. `--dry-run` checks the stored image and prints the rest. It only has steps to print while `latest.json` here names the new version, so run it after `./release.sh <version>` has built and before `./release.sh publish <version>`; at any other time it says there is nothing to withdraw. A dry run skips the checks that you are on an up-to-date, clean `main`.

- New downloads get the good version as soon as the image is put back, before the site deploy finishes.
- Someone running a withdrawn version is told at each start that it was withdrawn, with a download of the good one, if their version reads the `withdrawn` list: every version after 0.3.0 does. 0.3.0 and older ignore the list and are never offered a lower version, so they can only be reached by a higher version, with `minimum` to make it insistent.
- The list stays in `latest.json` when the fix ships, so a withdrawn version keeps being told to move.
- Only versions stored by `./image.sh publish` can be gone back to. Putting an older Origami over a newer one keeps scripts and settings as they are.
- Afterwards, say in the changelog that the version was withdrawn, and fix forward with a new version number: a withdrawn number is not used again.

### Watching what is served

`./watch.sh` checks, reading only, that origami.video serves what the GitHub releases hold:

- Every release and every file on it comes from the owner, and every `v*` tag marks a `Release <version>` commit on `main`.
- `latest.json` names GitHub's Latest release and `https://origami.video/Origami.dmg`.
- `Origami-<version>.dmg` has the SHA-256 GitHub gives the release's dmg, and `Origami.dmg` has the same ETag, so it is never downloaded and never counted.
- The 3D plugin has the SHA-256 its feed gives.

It downloads a file only when its ETag is not in the list `WATCH_SEEN` names. It remembers each tag and plugin version, and reports one that changes. `./watch.sh full`, which needs macOS, keeps no list and also checks that the plugin is signed as `video.origami.app.3d` by the team that signed the app in the release's dmg. Nothing runs either on a schedule: run it after a release, a site deploy or a rollback.

## House style

- No comments and no doc comments. Names carry the meaning.
- No code that is not used today: no options, traits, generics or builders for a future case.
- One file per concern until it passes about 300 lines. No `mod.rs` trees.
- Prefer a function to a type, a match to a trait, a tuple to a struct used once.
- Errors are `anyhow::Result` with `?`. A failure the script author can fix gets a variant in `origami-lang/src/error.rs` that names the script line.
- Add a dependency only if it removes more code than it adds. Shell out to ffmpeg instead of binding it.
- Test parsing and timeline math only.
- If a change makes something unused, delete it in the same change.

## Common changes

- **New clip method** (for example a new grade control): add it to `prelude.js`, carry the value on `Clip` or `Grade` in `origami-lang`, apply it in `origami-engine`, then add it to `DEFS` in `complete.rs` and, if it takes a number, a range in `knob.rs`.
- **New app interaction**: state goes on `Origami` in `main.rs`, input handling in `mouse.rs` or `keys.rs`, drawing in `view.rs`.
- **GPUI APIs**: the version is pinned to 0.2.2. Check the crate source before using a method; do not guess.
