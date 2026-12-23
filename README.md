# Origami

A video editor where the edit is a short JavaScript file. Write the script, watch the preview, and drag clips, keys and sliders in the app. Each edit you make with the mouse rewrites the script, so the file always holds the whole edit.

```js
settings({ fps: 30, size: [1920, 1080] })
cat(
  video("clips/intro.mp4").trim(0, 4),
  stack(
    video("clips/funny.mp4").trim(2, 8),
    caption("we made it").at(1).for(2),
  ),
)
```

Origami runs on Macs with Apple silicon (M1 or later) and macOS 15 or later. The app includes the ffmpeg it uses to read and export video.

## Install

### Download

1. Download [Origami.dmg](https://origami.video/Origami.dmg) from [origami.video](https://origami.video), open it and drag Origami to Applications.
2. Open Origami from Applications. It is signed with an Apple Developer ID and notarized, so macOS asks once whether to open an app downloaded from the internet: click **Open**.

### Build from source

You need the Xcode Command Line Tools (`xcode-select --install`), Rust from [rustup.rs](https://rustup.rs) and ffmpeg (`brew install ffmpeg`). `cargo run` and the tests use the ffmpeg on your PATH.

```
git clone https://github.com/DannyMang/origami.git
cd origami
cargo run --release --manifest-path origami-app/Cargo.toml -- path/to/edit.js
```

With no script it opens the launch screen. To make an app you can keep in Applications, run `./bundle.sh`. It builds an ffmpeg to put inside, then `dist/Origami.app` and `dist/Origami.dmg`.

## Your first project

1. Open Origami and click New project on the launch screen, or press ⌘N. Type a name for the project, pick where it goes in the folder list (the first time, it starts in `Movies/Origami`), and press Enter or click Create. Origami makes a folder with that name holding an `edit.js` script and opens it. It starts as five seconds of white.
2. Put a video at least 8 seconds long in that folder, at `clips/intro.mp4`, and replace the script with:

   ```js
   cat(
     video("clips/intro.mp4").trim(0, 3),
     stack(
       video("clips/intro.mp4").trim(5, 8),
       text("hello").at(1).for(2),
     ),
   )
   ```

3. Press ⌘S. The timeline now holds three seconds of the video, then three more with "hello" over the last two.
4. Drag the end of a clip on the timeline: the numbers in `.trim(…)` change with it.
5. Press ⇧⌘E, then click Export to make an MP4.

To open a script later, use ⌘O, or Control-click it in Finder and choose Open With › Origami.

The app is also the `origami` command-line tool, which renders a script without opening a window:

```
/Applications/Origami.app/Contents/MacOS/origami render edit.js out.mp4
```

## Docs

Read the guide and language reference at https://origami.video/docs/, where every example is rendered and the links between pages work.

Their source is in [`docs/pages`](docs/pages), one Markdown file per page: [Intro](docs/pages/00-intro.md), [Get started](docs/pages/00-start.md), [Basics](docs/pages/01-basics.md), [Video](docs/pages/02-video.md), [Arranging](docs/pages/03-arranging.md), [Methods](docs/pages/04-methods.md), [Color](docs/pages/05-color.md), [Editor](docs/pages/06-editor.md), [Shortcuts and settings](docs/pages/06-shortcuts-and-settings.md), [Motion](docs/pages/07-motion.md), [3D](docs/pages/07-space.md), [Agents](docs/pages/07-using-an-agent.md), [Supported formats](docs/pages/07-supported-formats.md), [Troubleshooting](docs/pages/07-troubleshooting.md), the [Changelog](docs/pages/08-changelog.md) and [Privacy](docs/pages/09-privacy.md).

`CONTRIBUTING.md` maps the code and `docs/README.md` explains how to build the docs.

## What stays on your Mac

Your scripts, footage and exports stay on your Mac. Origami keeps:

- `origami.lock` next to each script, which records the media the script uses.
- Saved versions of each script, unsaved code, your comments, export choices, the Open Recent list, the folder you last made a project in, your settings, the 3D plugin and your answer about reports, in `~/Library/Application Support/Origami`.
- A log of crashes, failed exports, failed saves and failed plugin downloads in `~/Library/Logs/Origami`. It can contain file names.
- What ffmpeg said about your footage (frame rates, timings and where each clip's first frame lands), with the paths of the media files you have used, and drawn 3D models, in `~/Library/Caches/Origami`. It is safe to delete, and macOS may clear it.

What it sends, in short:

- **Update check.** Each time it opens, Origami downloads one small file from origami.video to see if a newer version is out. Turn it off in Settings, or start it with `ORIGAMI_NO_UPDATE_CHECK=1`.
- **Usage and crash reports, only if you say yes.** The launch screen asks once. After a yes, a few anonymous events go to PostHog with a random install id and no script contents, file names, paths or user name. Origami › Share Usage and Crash Reports turns them off, and `ORIGAMI_NO_TELEMETRY=1` sends nothing and never asks. A copy you build yourself never asks and never sends reports.
- **3D plugin.** Opening Settings, under Plugins, downloads a small list from origami.video to see which version is out. The plugin itself is downloaded only when you click Download or Update.

The [privacy page](https://origami.video/privacy) lists every request, every event and field, what the website records, and how to delete what Origami keeps.

## Known limits

- Apple silicon and macOS 15 or later only.
- A project is a script file (`.js`). There is no import from other editors.
- SVG pictures are not read: export them as PNG first. [Supported formats](docs/pages/07-supported-formats.md) lists what works.

## Report a bug

Open an issue at [github.com/DannyMang/origami/issues](https://github.com/DannyMang/origami/issues), or write to support@origami.video, with your macOS version, the Origami version shown on the launch screen, what you did and what happened, and the smallest script that shows it. If Origami crashed, attach `~/Library/Logs/Origami/origami.log` after checking it for anything private; if it quit without writing there, attach the newest `origami-app` report in `~/Library/Logs/DiagnosticReports` instead, checked the same way.

Report security problems privately, as [SECURITY.md](SECURITY.md) describes, not in an issue.

## Uninstall

Quit Origami and drag it from Applications to the Trash. To remove what it keeps, also delete `~/Library/Application Support/Origami`, `~/Library/Logs/Origami` and `~/Library/Caches/Origami`. Your scripts, the `origami.lock` beside each one, your footage and your exports stay where they are.

## Licence

[GPL-3.0-only](LICENSE) (version 3 of the GNU General Public License, and no later version), copyright 2026 Daniel Ung: use, change and share Origami for any purpose. If you share it or a changed version, share the source under the same licence. Videos you make with Origami are yours and the licence does not cover them. The open-source crates Origami is built with are listed in [THIRD-PARTY.md](THIRD-PARTY.md), with their licence texts in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
