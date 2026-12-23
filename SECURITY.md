# Security

## Supported versions

Only the newest release gets fixes. Origami checks for a newer version each time it opens unless you switch that off in Settings, and Origami › Check for Updates… checks on demand.

## Reporting a problem

Do not open a public issue for a security problem. Use **Report a vulnerability** on the [Security tab](https://github.com/DannyMang/origami/security/advisories/new), which reaches the maintainer privately. If you cannot use GitHub, write to support@origami.video.

Include the Origami version shown on the launch screen, your macOS version, what someone could do with the problem, and the smallest script, media file or steps that show it. The fix is released first; the report is then made public, crediting you unless you would rather not be named.

## What counts

A script is code you run, so Origami keeps it inside limits. Any way around them is a security problem:

- A script can read a file your account can read only by naming it, and cannot reach the network, run programs or write files other than its own `origami.lock`.
- A script that runs too long, or uses more than 2 GB of memory, is stopped without taking Origami down with it.
- The update check downloads one small file, `https://origami.video/latest.json`, and only ever offers an address under `https://origami.video/` to open.
- Usage and crash reports are sent only after a yes, and carry only what the [privacy page](https://origami.video/privacy) lists: never script contents, file names, paths or your user name.
- While it is open, Origami answers coding agents on `127.0.0.1`, port 47600 unless you change it. Only programs on your Mac can reach it, and a request sent by a web page is refused. There is no password: any program on the Mac can use it, including programs run by other accounts.
- Nothing the agent address offers changes a script or footage. It reads the open project and your comments on it, can check a comment off, and can ask Origami to open another script.
- An agent can open only a script your account owns, on a drive on this Mac that keeps track of who owns files, where no other account can change the script or a folder above it through permissions or an access list. Files in a folder shared through iCloud Drive or Dropbox can still be changed by the people it is shared with.
- The 3D plugin is downloaded only when you ask for it in Settings, from an address under `https://origami.video/`. It is kept only if it has the SHA-256 the site's plugin list gives for it and, in the released app, is signed by Origami's developer team.
- Origami never deletes, truncates or writes over footage, and writes a script only when it is saved.

Problems in ffmpeg itself belong with [FFmpeg](https://ffmpeg.org/security.html).
