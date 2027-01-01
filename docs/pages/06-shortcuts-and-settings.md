# Shortcuts and settings

Every key, command, menu item and setting in the app. [Editor](editor.html) explains the tools they belong to.

## Settings

Press cmd+, or click the gear at the top right of the window. The settings page takes the place of the editor. Pick a group on the left, or type to search every setting and shortcut by name. Changes apply and save as you make them. Esc or ← closes the page.

| Group | Setting | Starts as |
|---|---|---|
| General | Check for updates on launch | on |
| | Share usage and crash reports | off until you say yes |
| | New project folder | `~/Movies/Origami` |
| | New project frame rate: 24, 30 or 60 | 30 |
| | Remember window size and layout | on |
| Editor | Vim mode: see [Keyboard mode](#keyboard-mode) | off |
| | Font size, 9 to 28 | 13 |
| | Tab width: 2, 4 or 8 | 2 |
| | Line numbers, Autocomplete, Fold long blocks on open | on |
| Timeline | Snapping | on |
| | Loop playback | off |
| | Scroll wheel: zooms or pans. With pans, cmd+scroll zooms | zooms |
| | Thumbnails on video clips, Waveforms on audio clips | on |
| | New text clip length, 0.5 to 60 seconds: new text, drawn shapes and dropped pictures | 3 seconds |
| Preview | Default quality: Auto, Full, Half or Quarter | Auto |
| | Use proxy files while scrubbing: a camera's small `.LRF` copy beside the clip | on |
| | Frame cache memory. Auto is an eighth of the Mac's memory, up to 1 GB | Auto |
| | Media cache: clear what Origami has read and drawn | |
| Audio | Output device, Microphone | System default |
| Export | Format, Quality, Resolution and Include audio that the [Export](editor.html#export) dialog starts with | H.264, High, Timeline, on |
| | ffmpeg | found automatically |
| Files | Reload when the script changes on disk | on |
| | Merge disk changes into unsaved code | on |
| | History size per project: 20, 50 or 200 MB, or 1 GB | 50 MB |
| | Saved history: clear every project's versions | |
| Agent | Up to 8 [agents](using-an-agent.html) that called in the last minute, the port (1024 to 65535) and the setup command | 47600 |
| Plugins | Download, update or remove the 3D objects plugin that draws [models](space.html#model) | not installed |
| Keyboard | The key for each command | see [Shortcuts](#shortcuts) |

- Reset this page (Reset all shortcuts in Keyboard; Plugins has none) puts one group back to its defaults, and Reset all settings… in General puts back every setting and shortcut.
- A script's own `settings({ fps, preview, proxy })` wins over the defaults here. Default quality is used when the script says `"auto"` or nothing, and proxies are used only when both allow them.
- With reloading off, a script that changes on disk leaves the code as it is and a bar above it asks whether to keep yours or use the file's. The same goes when you have unsaved code, whether merging is on or off.
- A different ffmpeg or agent port takes effect the next time Origami opens. The ffmpeg you pick needs `ffprobe` in the same folder, or Origami looks for ffprobe as before.

Settings are kept in `~/Library/Application Support/Origami/settings.json`, a plain file you can also edit by hand while Origami is closed. Reveal in Finder in General shows it. A value Origami cannot read goes back to its default and the rest are kept. If the whole file is not valid JSON, Origami moves it aside as `settings.broken.json` and starts from the defaults.

## Shortcuts

These are the keys Origami starts with. Keys without cmd work while you are not typing in the code: press Esc to leave it.

| Key | What it does | Can be changed |
|---|---|---|
| Space | play, pause | yes |
| l | play. While it plays: faster, up to 2x | yes |
| k | stop. A 2x speed goes back to 1x | yes |
| j | jump back one second | yes |
| ← → | one frame back, forward | yes |
| home, end | start, end of the video. While you type in the code: start, end of the line | yes |
| ↑ ↓ | previous, next cut: the nearest place where a clip starts or ends. While you type in the code: one line up, down | yes |
| f | full-screen preview | yes |
| s | split at the playhead: the selected clip, or the one under the playhead when it is not in the selected one. cmd+k and cmd+b, which do it in other editors, only say so in the status bar | yes |
| none until you choose one | Trim start to playhead: remove the clip from its start to the [playhead](editor.html#trim-to-the-playhead) and close the gap. It takes the same clip as s | yes |
| none until you choose one | Trim end to playhead: remove the clip from the playhead to its end and close the gap | yes |
| delete | delete the selected clips, or the selected key in the Motion tab. With a gap selected: close it | yes |
| shift+delete | delete the selected clips and [close the gaps](editor.html#close-gaps) they leave | yes |
| t | type tool | yes |
| r | [rectangle tool](editor.html#rectangle-tool) | yes |
| c | comment tool | yes |
| cmd+d | duplicate the selected clips. The status bar then names the key that dissolves, which is cmd+d in other editors | yes |
| cmd+t | dissolve the selected clip into the next one, or every cut between the selected clips | yes |
| cmd+x, cmd+c, cmd+v | cut, copy, paste: text while the caret is in the code, the selected clips otherwise | |
| opt+cmd+v | [paste the look](editor.html#paste-a-look) of the copied clip on the selected clips | |
| cmd+z, cmd+shift+z | undo, redo | |
| cmd+s | save | yes |
| cmd+f | search the code | yes |
| cmd+g, cmd+shift+g | next, previous match | |
| cmd+a | select every clip, or all the code while the caret is in it | |
| Esc | let the selected clips go, when nothing else is open | |
| cmd+← cmd+→ | start, end of the line. With shift, selects | |
| cmd+↑ cmd+↓ | start, end of the script. With shift, selects | |
| cmd+opt+[, cmd+opt+] | fold, unfold at the caret | yes |
| cmd+=, cmd+- | bigger, smaller code | yes |
| cmd+0 | reset the panes, the code size and the timeline's zoom | yes |
| cmd+n | new project | yes |
| cmd+o | open a script | yes |
| tab | go to the [Assets](editor.html#assets) list and back. There the arrows pick a file and enter adds it at the playhead | |
| i, o | in the player of a file in [Assets](editor.html#assets): mark where the part to add starts and ends. There space, the arrows and enter act on the player too | |
| cmd+i | import files into the project, as Import… in [Assets](editor.html#assets) does | yes |
| cmd+shift+e | export | yes |
| cmd+y | history | yes |
| cmd+, | settings | yes |
| cmd+w | close the window | |
| cmd+m | minimize | |
| cmd+h, cmd+opt+h | hide Origami, hide the others | |
| cmd+q | quit | |
| : | type a [command](#commands) | |

To change one, open Settings › Keyboard, click the shortcut and press the new keys. Esc cancels.

- A shortcut that has cmd here needs cmd in its new keys. One without it takes a single key without cmd.
- If another command has the keys, Origami asks. Use here instead takes them. Use here, then set… takes them and goes straight on to recording new keys for the command that lost them.
- Keys Origami keeps for itself, such as cmd+q and cmd+c, are refused.
- A blue dot marks a changed shortcut, with Reset beside it. The help sheet (`:help`) shows the starting keys and names every shortcut you changed.

## Keyboard mode

Vim mode drives the timeline with vim-style keys. It is off until you turn it on in [Settings](#settings), under Editor.

The left end of the status bar shows the mode. Origami starts in `-- MOUSE --`, where everything on the [Editor](editor.html) page works. With Vim mode on, press Esc with nothing else open, or click the mode, for `-- NORMAL --`: the mouse no longer edits, and the keys below replace the ones without cmd. `i` or another click goes back.

| Key | What it does |
|---|---|
| `h` `l` | one frame back, forward |
| `H` `L` | one second back, forward |
| `w` `b` | next, previous clip edge |
| `0` or `gg`, `$` or `G` | start, end |
| `j` `k` | let the selected clip go and pick which of the clips under the playhead the keys act on |
| `<` `>` | move the selected clips one frame earlier, later |
| `x` | delete the selected clip |
| space | play, pause |
| `m` + letter, `'` + letter | set a mark at the playhead, jump to it |
| `v` | start a range at the playhead. `v` again or Esc drops it |
| `y` | copy the selected clip as code, such as `intro.trim("0:02.00", "0:05.00")`. With a range, only that part |
| `gd` | open the script at the clip's line in `$EDITOR`, or Zed. It must be an editor with its own window |
| `/` | search clip names. Enter jumps to the next clip whose name holds the text, then `n` and `N` go to the next and previous |
| `za` `zM` `zR` | fold at the clip's line, fold all, unfold all |
| `t` | the [type tool](editor.html#type-tool) |
| `r` | the [rectangle tool](editor.html#rectangle-tool) |
| `c` | a [comment](editor.html#comments) |
| `.` | run the last command again |
| `:` | type a [command](#commands) |

A number first repeats a move: `5l` is five frames forward, `3w` three clip edges.

## Commands

Press `:` in either mode while you are not typing in the code, type a command and press Enter.

| Command | What it does |
|---|---|
| `:1:05` or `:goto 1:05` | moves the playhead to that time |
| `:f 1800` | moves the playhead to that frame |
| `:e other.js` | opens another script in the same folder |
| `:set loop` | plays in a loop: between marks `a` and `b` when both are set in [Keyboard mode](#keyboard-mode), the whole video otherwise. `:set noloop` stops looping |
| `:export name.mp4`, `:export --dry-run` | see Export without the dialog, under [Export](editor.html#export) |
| `:history`, `:history clear` | see [History](editor.html#history) |
| `:ir` | writes the timeline as JSON to `.origami/ir.json` in the project folder |
| `:help` | shows a sheet of keys. Esc closes it |
| `:q` | closes the window, and quits Origami when it is the last one. With unsaved changes it says so, and `:q!` closes without saving |

## Layout

Drag the edge between panes to resize. cmd+0 resets the panes, the code size and the timeline's zoom.

The button left of the gear, at the top right, and View › Show or Hide Code Panel put the right pane, with the code and Assets, away and bring it back. The picture and the timeline take its space. A window opens the way the last one was closed. The pane comes back by itself when something needs it: cmd+f, History, Import…, a click on a box in the Graph tab, adding a text or caption from the + menu, cmd+0, or a script that changed on disk while you were editing it. While it is hidden, an error in the script shows in the status bar with a link to its line.

The ⋯ menu in the timeline bar has zoom in, zoom out, full screen, bigger code, smaller code, reset layout, export and the preview quality.

When the left pane is too narrow for the whole timeline bar, the bar leaves out what does not fit, in this order: the timecode (the status bar still shows it), then undo, redo, delete and the microphone, then the speed, T, ✎, comment and + buttons. The tabs, the transport buttons, the record button and ⋯ always stay, and everything comes back when the pane is wide enough.

## Menus

The menu bar shows each item's shortcut beside it, except for Split at Playhead, whose key is `s`. While a menu in the window is open, keys without cmd or ctrl do nothing, except Esc, which closes it. The list of comments leaves the keys to the timeline.

| Menu | Items |
|---|---|
| Origami | About Origami, Check for Updates…, Settings…, Share Usage and Crash Reports, Hide Origami, Hide Others, Quit Origami |
| File | New, Open…, Open Recent, Save, History…, Import…, Export…, Import Notes…, Close Window |
| Edit | Undo, Redo, Cut, Copy, Paste, Duplicate, Dissolve into Next, Split at Playhead, Delete and Close Gap, Select All, Find |
| View | Full-screen Preview, Show or Hide Code Panel, Bigger Text, Smaller Text, Actual Size, Fold, Unfold |
| Window | Minimize, Zoom |
| Help | Origami Docs, What's New, Copy Agent Setup Command, Report a Bug…, Show Crash Log |

- **Origami Docs** opens these pages.
- **About Origami** shows the version, the copyright, the licence and a button for the third-party notices.
- **Check for Updates…** says whether a newer version is out, with a Download button, or "Could not check for updates" when it cannot reach origami.video. Origami also checks when it opens, unless Check for updates on launch is switched off in Settings. When the version you run is no longer supported, an alert says so each time it opens, with Download and Later; Origami keeps working either way. Starting it with `ORIGAMI_NO_UPDATE_CHECK=1` set skips the check.
- **Share Usage and Crash Reports** turns anonymous usage and crash reports on or off; a tick shows they are on. The launch screen asks once, Yes or No thanks, and nothing is sent before a yes. Starting Origami with `ORIGAMI_NO_TELEMETRY=1` set turns them off and hides the question and the menu item. [Privacy](privacy.html) lists exactly what is sent.
- **Actual Size** does the same as cmd+0: it resets the panes and the timeline's zoom as well as the code size.
- **What's New** opens the [changelog](changelog.html).
- **Copy Agent Setup Command** copies the line that connects a coding agent to Origami: see [Agents](using-an-agent.html).
- **Report a Bug…** opens a message to support@origami.video in your mail app with the Origami and macOS versions filled in. **Show Crash Log** shows `~/Library/Logs/Origami` in Finder. See [Troubleshooting](troubleshooting.html).
