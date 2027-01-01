# Troubleshooting

Find the message Origami shows, or what went wrong, and the fix beside it.

## Origami will not open

Origami needs a Mac with Apple silicon (M1 or later) and macOS 15 or later. It does not run on Intel Macs.

The first time you open it, macOS asks whether to open an app downloaded from the internet. Click **Open**. If macOS says the app is damaged or cannot be checked, download [Origami.dmg](https://origami.video/Origami.dmg) again and drag a fresh copy into Applications.

## After a crash

Open the script you were working on. If it had unsaved code, Origami puts that code back and shows a bar above it. `keep mine` saves the code. `use disk` drops it and goes back to the file.

After a crash that reached the log, the launch screen shows "Origami quit unexpectedly last time · Report a Bug". Click it to start an email to support.

Help › Show Crash Log shows the log, `~/Library/Logs/Origami/origami.log`, in Finder. If Origami quit without writing there, macOS keeps its own report: the newest file starting with `origami-app` in `~/Library/Logs/DiagnosticReports`.

## The script has an error

The status bar shows the error with its line. The timeline and preview stay on the last version that worked. [Problems](editor.html#problems) explains how lines are marked. Only some mistakes are marked as you type: one that Origami finds by running the script, such as a misspelled method or a colour name, shows after you save with cmd+s.

| Message | Fix |
|---|---|
| `this ( is never closed` | Close that bracket. The line named is the one that opens it |
| `SyntaxError: abrupt end` | The script stops in the middle of something, such as `const a =`. Finish it |
| `SyntaxError: unexpected token '.'` | A method was added after the comma at the end of the line. Move the comma behind it: `video("a.mp4").scale(0.5),` |
| `SyntaxError: unterminated string literal` | Close the quote on that line |
| `ReferenceError: txt is not defined` | Correct the name, or define it first |
| `morph is not a clip method: check the spelling` | Correct the name, or use one from [Methods](methods.html). A script written for a later version of Origami may need an update: see the [changelog](changelog.html) |
| `text has no option "colour": did you mean color?` | Use the name it suggests |
| `"red" is not a colour: write hex` | Write the colour as hex, such as `"#ff0000"`, and click it for the colour wheel |
| `script must end with a clip` | Make the last line the clip to show, such as `stack(title, tag)` |
| `b is defined below, on line 2; a clip can only follow one defined above it` | Move that definition above the clip that follows it |
| `a loop ran more than 100 million times, so the script was stopped: check that it can end` | Give the loop a way to end, or fewer passes |
| `script took too long: stopped after 10 seconds` | Do less work in the script. See [Limits](basics.html#limits) |
| `script took too long: its animated values were still being worked out after 30 seconds` | Animate fewer or shorter clips, or lower `fps` |
| `script used too much memory: stopped at 2048 MB` | Build shorter lists and fewer clips |

The number of seconds in a message can differ.

## The script is empty or was changed by mistake

Press cmd+z in the code. If that does not bring it back, open [History](editor.html#history) with cmd+y, click the version you want and then **Restore this version**.

## A file is not found or will not play

Paths in a script are relative to the script's folder.

| Message | Fix |
|---|---|
| `video("clips/intro.mp4") points to a file that does not exist` | Check the spelling and the folder, or move the file back. A web address gives this message too: download the file first |
| `SVG pictures are not supported: export it as PNG first` | Export the picture as PNG |
| `this is … video, which Origami cannot read: convert it to H.264, HEVC or ProRes first` | Convert the file. [Supported formats](supported-formats.html) lists what Origami reads |
| `cannot be read as video` | The file holds no video or sound. Check that it is the right file |
| `cannot be read as a still image` | Use `video` for a film or an animated picture |
| `the file may be damaged` | Copy the file from the camera or drive again |
| `playlist files are not supported: use a video or sound file` | Use the media file itself |
| `font("Name") is not a font installed on this Mac, or a font file next to the script` | Pick one from the [font list](editor.html#fonts), or put the font file next to the script |
| `has not been read after 30 seconds: macOS may be waiting for you to allow access to its folder` | Answer the question macOS shows. Origami tries again by itself |
| `changed since origami.lock (use --relock)` | From the `origami` command only: a media file was replaced since the script last ran. Add `--relock` to accept the new file |

## An export fails or stops

The message stays at the bottom of the window until you press Escape or start another export.

| Message | Fix |
|---|---|
| ends in `Permission denied` | Save to a folder you can write to, such as Movies |
| ends in `No such file or directory` | Check that the destination folder and the script's files have not been moved or renamed |
| ends in `No space left on device` | Free some disk space, or save to another drive |
| `would overwrite …, which line 2 reads: pick another name` | Choose a name that is not one of the script's own files |
| `ffmpeg made no progress for 30 seconds` | Export again with other apps closed |
| `reading the media took too long while the Mac was busy, so frames could be wrong: try again` | Close other apps and export again |
| `nothing to export: the timeline is empty` | Add a clip to the script |
| `nothing to export: the timeline has no sound` | Add a sound or a video with sound, or turn up one that is muted |
| `this ffmpeg cannot make MP3: export M4A or WAV` | Use a name ending in `.m4a` or `.wav`, or an ffmpeg with an MP3 encoder |
| `would be drawn over 16384 pixels on a side or 64 million in all at this export size` | Export smaller, or lower the clip's size or scale |

If the script has an error, Origami asks "Export the last version that worked?". Click Cancel to fix the error first.

## The 3D plugin will not download

`model()` clips need the 3D plugin, which Origami downloads from origami.video when you click Download in Settings, under Plugins.

| Message | Fix |
|---|---|
| `model() needs the 3D plugin: get it in Settings, under Plugins` | Click Download there |
| `Could not reach origami.video` | Check your connection and your free disk space, then try again. A full disk gives this message too |
| `The download was damaged: nothing installed` | Try again |
| `This plugin needs Origami … or later` | Update Origami first |
| `The installed plugin is not signed by Origami: download it again` | Click Download |
| `Could not save the plugin` | Check that your account can write to `~/Library/Application Support/Origami/plugins` |

## A voiceover records only silence

`heard only silence, nothing added: allow the microphone in System Settings, Privacy & Security` means no sound reached Origami. Allow Origami under Microphone there, then check which microphone is picked in Settings, under Audio.

## An agent cannot connect

- Origami has to be open.
- If Claude Code shows Origami's tools in one folder only, it was added without `--scope user`. Run `claude mcp remove origami` in that folder, then use the line in [Agents](using-an-agent.html#connect).
- If the menu says `no agent can connect: the port is in use, pick another in Settings, under Agent`, follow [Change the port](using-an-agent.html#change-the-port).

## Report a bug

Help › Report a Bug… starts an email to [support@origami.video](mailto:support@origami.video) with your Origami version, macOS version and chip filled in. You can also open an issue at [github.com/DannyMang/origami/issues](https://github.com/DannyMang/origami/issues). Include:

- your macOS version and the Origami version shown on the launch screen,
- what you did and what happened,
- the smallest script that shows it,
- the crash log, if it crashed, after checking it for anything private.

Report security problems privately, as [SECURITY.md](https://github.com/DannyMang/origami/blob/main/SECURITY.md) describes.

## Uninstall

Quit Origami and drag it from Applications to the Trash. To remove what it keeps, also delete:

- `~/Library/Application Support/Origami`: saved versions, recovered code, comments, export choices, Open Recent, settings, plugins and your answer about reports
- `~/Library/Logs/Origami`: the crash log
- `~/Library/Caches/Origami`: what Origami read about your media, drawn 3D models, and the copies it makes of reversed sound and video

Your scripts, the `origami.lock` beside them, voiceover takes, footage and exports stay where they are.
