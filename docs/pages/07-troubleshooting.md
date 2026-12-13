# Troubleshooting

## Origami will not open

Origami needs a Mac with Apple silicon (M1 or later) and macOS 15 or later. It does not run on Intel Macs.

The first time you open it, macOS asks whether to open an app downloaded from the internet. Click **Open**. If macOS says the app is damaged or cannot be checked, download [Origami.dmg](https://origami.video/Origami.dmg) again and drag a fresh copy into Applications.

## After a crash

Open the script you were working on. If it had unsaved code, Origami shows a bar offering the code it kept: choose to keep it or to go back to the file on disk.

Origami writes what went wrong to `~/Library/Logs/Origami/origami.log`. In Finder, choose Go › Go to Folder… and paste `~/Library/Logs/Origami` to find it. If Origami quit without writing there, macOS keeps its own report: the newest file starting with `origami-app` in `~/Library/Logs/DiagnosticReports`.

## An export fails or stops

The message at the bottom of the window says why. The usual causes are a full disk, a destination folder that cannot be written to, or a source file that moved after the script was opened. An export that makes no progress for 30 seconds is stopped.

## A file is not found or will not play

Paths in a script are relative to the script's folder. [Supported formats](supported-formats.html) lists what Origami reads; SVG pictures are not read, so export them as PNG first.

## The 3D plugin will not download

`model()` clips need the 3D plugin from Settings › Plugins, which downloads it from origami.video. If it says it could not reach origami.video, check your connection and try again.

## Report a bug

Write to [support@origami.video](mailto:support@origami.video) or open an issue at [github.com/DannyMang/origami/issues](https://github.com/DannyMang/origami/issues). Include:

- your macOS version and the Origami version shown on the launch screen,
- what you did and what happened,
- the smallest script that shows it,
- the crash log, if it crashed, after checking it for anything private.

Report security problems privately, as [SECURITY.md](https://github.com/DannyMang/origami/blob/main/SECURITY.md) describes.

## Uninstall

Quit Origami and drag it from Applications to the Trash. To remove what it keeps, also delete:

- `~/Library/Application Support/Origami`: saved versions, recovered code, export choices, Open Recent, plugins and your answer about reports.
- `~/Library/Logs/Origami`
- `~/Library/Caches/Origami`

Your scripts, the `origami.lock` beside each one, your footage and your exports stay where they are.
