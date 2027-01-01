# Privacy

Last updated December 23, 2026.

Origami has no account and no sign-in. Your scripts, footage and exports stay on your Mac. This page lists every request the app and this website make, what each one carries, and how to turn it off.

## What Origami sends

Origami contacts two hosts: `origami.video`, for the update check and the 3D plugin, and `us.i.posthog.com`, for usage and crash reports, only after you say yes.

### Update check

- **When.** Each time Origami opens, and when you pick Origami › Check for Updates….
- **What.** It downloads one small file, `https://origami.video/latest.json`, which holds the newest version number. The request carries no id and nothing about your project. Cloudflare, which hosts the site, sees your IP address, as with any download.
- **Turning it off.** Switch off Settings › General › Check for updates on launch. Origami then makes no request when it opens; Check for Updates… in the menu still works when you pick it. In Origami 0.3.0 and earlier the switch only hid the answer and the request was still made; use the variable below with those versions.
- Starting Origami with `ORIGAMI_NO_UPDATE_CHECK=1` set stops every check, including the one in the menu.

### Usage and crash reports

These are off until you say yes. The launch screen asks once: "Help improve Origami? Send anonymous usage and crash reports." Nothing is sent before you click Yes, and nothing is sent after you click No thanks.

After a yes, each event is one small request to PostHog at `us.i.posthog.com`. These are all the events:

| Event | When | What it adds |
|---|---|---|
| `app opened` | Each time Origami opens | Nothing |
| `exported` | An export from the app ends | The codec (`h264`, `hevc`, `prores`, `m4a`, `wav` or `mp3`), the frame width and height, the length in whole seconds, and whether it succeeded |
| `type tool used` | The T tool places a text | Nothing |
| `text edited on picture` | You retype a text on the preview and save it | Nothing |
| `font picked` | You choose from the font list | Nothing. The font's name is not sent |
| `voiceover recorded` | A recorded take is added to the script | Nothing. No sound is sent |
| `crash` | The next time Origami opens after a crash | The source file, line and column in the code where it happened, and the error message only when it is one of a fixed list of standard messages, such as `index out of bounds: the len is 3 but the index is 7`. Any other message is sent as the single word `panic` |

Every event also carries:

- A random install id: 16 random bytes made when you first say yes. It is not derived from your Mac, your name or your files.
- Origami's version, the macOS version and the chip type (`aarch64` or `x86_64`).
- Two marks that tell PostHog not to keep a person profile for the event and not to look up a location from the address.

PostHog receives the request, so it sees your IP address.

Never sent: script contents, the names or paths of files, folders, media and fonts, your user name, and anything from the `origami` command-line tool. A crash that happens while reports are off is not sent later.

**Turning it off.** Pick Origami › Share Usage and Crash Reports in the menu bar, or the same switch in Settings › General. A tick shows it is on. Starting Origami with `ORIGAMI_NO_TELEMETRY=1` set sends nothing and hides the question, the menu item and the switch.

Your answer and the install id are kept in `~/Library/Application Support/Origami/pulse`. Delete that file while Origami is closed and it asks again; a new yes makes a new id.

**Built from source.** A copy you build yourself never asks and never sends reports, unless you compile it with your own PostHog key. It still checks for updates unless you turn that off.

### 3D plugin

When you open Settings › Plugins, Origami downloads a small list from `https://origami.video/plugins/3d.json` to see which version is out. When you click Download or Update, it downloads the plugin from an address under `https://origami.video/` and keeps it only if its SHA-256 matches the one in the list and it is signed by the team that signed the app. Neither request carries an id. The site records both as described under [This website](#this-website). `ORIGAMI_NO_UPDATE_CHECK=1` skips the list when you open Settings › Plugins. Clicking Download or Update still downloads the list, then the plugin.

### Environment variables

`ORIGAMI_NO_TELEMETRY` and `ORIGAMI_NO_UPDATE_CHECK` apply only when Origami is started from a terminal that sets them, such as `ORIGAMI_NO_TELEMETRY=1 /Applications/Origami.app/Contents/MacOS/origami-app`. Opening it from the Dock or Finder does not read them.

### Links

Links to the docs, the changelog, a download or the author's page open in your browser when you click them. The site you land on sees that visit.

## What stays on your Mac

None of this is sent anywhere. A backup, or anyone who can read your account's files, can see it.

- **Next to your script.** `origami.lock`, which records the media the script uses, and `voice/take-N.wav` for each voiceover you record. The commands `:ir` and `:export --dry-run` write `.origami/ir.json` and `export.sh` there.
- **`~/Library/Application Support/Origami`.** Saved versions of each script (`history`), unsaved code, kept until you save it (`recovered`), your export choices (`export`), comments pinned on the picture (`comments`), the Open Recent list (`recent`), your settings (`settings.json`), your answer about reports and the install id (`pulse`), and the 3D plugin (`plugins`).
- **`~/Library/Logs/Origami`.** A log of crashes, failed exports with the end of what ffmpeg said, failed saves and failed plugin downloads, in `origami.log` and `origami.log.old`. It can contain file paths. The log itself is never sent; a crash report, described above, is built from it only after a yes.
- **`~/Library/Caches/Origami`.** What ffmpeg reported about your footage, with the paths of the media files you used, drawn frames of 3D models, and the copies Origami makes of sound and video you play backwards. This folder is safe to delete.

History keeps text you later deleted, so a password pasted into a script stays in its saved versions. To remove one script's versions, use clear in the History list or `:history clear`; [History](editor.html#history) says how long versions are kept.

To remove everything, quit Origami and delete the three folders above.

## Microphone

Origami uses the microphone only while you record a voiceover. The take is saved as a file in your project's `voice` folder. It is not sent anywhere.

## Coding agents

While it is open, Origami listens for coding agents on `127.0.0.1`, port 47600 unless you change it in Settings. That address is reachable only from programs on your Mac, not from the network, and requests sent by a web page are refused. There is no password: any program on this Mac can use it while Origami is open, including programs run by other accounts. Whatever an agent reads goes wherever that agent sends it: your script, file paths, clip times, recent projects, comments and pictures of your video. See [Agents](using-an-agent.html).

## Scripts

A script is code that Origami runs. It can read any file your account can read when it names it, as footage, sound, images, captions, fonts, LUTs or 3D models, and what it reads can show in the preview and the export. It cannot use the network: web addresses are refused, and ffmpeg is started with only local files allowed. Open scripts from people you trust, as you would any document that runs code.

## This website

`origami.video` is hosted on Cloudflare.

- **Cookies.** The site sets none.
- **Downloads.** When the disk image, the plugin list or a plugin file is downloaded, the site records the request method, which build of the file was served, the country Cloudflare derived from the address, the referrer and the browser's user agent. It does not record the IP address. These records are kept in an analytics store for about three months and are used to count downloads.
- **Cloudflare.** As the host, Cloudflare sees the IP address of every request and keeps request logs for the site.
- **Page analytics.** The pages use Cloudflare Web Analytics to count page views and measure load times. The script comes from Cloudflare at `static.cloudflareinsights.com`. It uses no cookies, stores nothing in your browser, does not fingerprint visitors and does not track them across other sites.
- **Other parties.** Apart from that, the pages load no fonts, scripts or embeds from other servers. Fonts and videos are served from `origami.video`. The download page starts the download of the disk image by itself.

## Contact

Questions about this page: support@origami.video.
