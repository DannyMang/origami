# Editor

## Autocomplete

A list of matching names opens under the caret as you type. It lists only what Origami has.

- After a dot on a clip: methods (`trim`, `speed`, `temperature`, ...).
- At the start of a word: clip functions (`video`, `sound`, `text`, `cat`, `stack`, ...) and the variables defined in the file.
- Inside the quotes of `video("`, `sound("`, `image("`, `captions("`: files in that folder.
- Inside the quotes of `look("` and `inputLut("`: `.cube` files and look names.
- Inside the quotes of `font: "`: the font files beside the script or in `fonts/`, and every installed font. Inside `align: "`: `left`, `center` and `right`.
- After a clip's name and a dot inside `pos(`, `scale(`, `rotate(`, `opacity(`, `shown(`, `add(` or `mul(`: the properties that can be [followed](motion.html#connections), such as `pos.x` and `opacity`.

Keys: up and down move, enter or tab accepts, esc closes.

```js
clip.te
//    temperature  amount
```

## Click controls

Hover a call that takes numbers. It underlines. Click it to open its controls. Dragging rewrites the numbers in the script and the preview follows. Esc or a click outside closes it. cmd+z undoes one whole drag.

| Value | Control | Calls |
|---|---|---|
| Number | slider | `speed`, `volume`, `scale`, `opacity`, `rotate`, `shown`, `pos`, `trim`, `fade`, text and caption `size`, `look` intensity, every colour slider, `displace` amount (0 to 100 pixels) and size |
| Hue and amount | colour wheel, plus sliders | `shadowTint`, `highlightTint`, `wheel` |
| Points | curve pad, plus sliders | `curve`, `hueVsSat`, `hueVsHue`, `hueVsLuma`, `lumaVsSat`, `satVsSat` |
| Colour | a square with saturation across and brightness down, a hue slider, a row of swatches (white, black and the eight colours picked last) and a strength slider for how solid it is | any hex colour: `color`, the `color` and `background` options, `duotone`, `hslSecondary` key |

```js
clip.temperature(-10)
//   click, then drag the slider from -100 to 100
```

- A time written as `"0:10"` becomes seconds once you drag it.
- A value that is a variable or a sum gets no control. Nor do keys, or a value that follows another clip.
- `trim` slides up to the length of the file and `fade` up to the length of the clip, so they need a clip that is on the timeline.
- `loop`, `for`, `at` and `shift` have no range to slide over, so they get no control. Type the number, or drag the clip on the [timeline](#timeline).
- On a curve pad, drag a point to move it, click empty space to add one, and double-click a point to remove it.
- Curve pads are coloured by what they act on: a hue strip for the hue curves, grey for luma, grey to vivid for saturation, and red, green or blue for those channels.
- Not built yet: picking a colour from the preview, a frame scrubber for times.

## Type tool

Click the T beside the speed button, or press `t`, then click anywhere in the picture: Origami adds `text("text").at(<playhead>).for(3).pos(x, y)` to your script with its top-left corner at the spot you clicked, and you type the words right there. Enter saves them, Esc removes the new text, and the size slider, colour wheel and dragging in the preview edit it afterwards.

## Pen tool

Click the ✎ beside the T, then click points around a shape in the picture. Click the first point again, after at least three, to close it. Origami writes the shape above the script's last statement as a [path](video.html#path) named `shape`, then `shape2` and so on, as one undo step. Esc, or the ✎ again, cancels.

To draw a line instead of a shape, press Enter or double-click after at least two points. The path is then written with `width: 4`, which leaves it open and draws the line through the points.

```js
const shape = path([
  [0.25, 0.25], [0.75, 0.25], [0.5, 0.75],
], { curve: true })
```

The shape is not shown until you use it: add it to a `stack`, or use it as a [matte](arranging.html#matte) with `clip.matte(shape)`.

Double-click the shape's name in the script to outline it on the picture until Esc. When the shape is on the timeline, the playhead also moves to where it first appears.

## Comments

Leave notes on the picture for a coding agent to act on. Click the speech bubble beside the ✎ under the preview, or press `c`, and over the picture the pointer becomes a blue teardrop whose sharp corner is the spot. Click the spot you mean: Origami pauses and pins a comment there at the playhead, drawn as the same teardrop. Type it, then Enter keeps it and Esc drops it.

The speech bubble beside the gear shows how many comments are not done yet and lists them all, each with its time. Click one to go to its frame, where its pin and words show on the picture while paused. The circle checks a comment off, or opens it again, and the cross deletes it. A checked-off comment leaves the picture: click it in the list to see it there again, until your next click. An agent that made the change checks it off itself: see [Agents](using-an-agent.html#comments).

Comments are kept for each script on your Mac, not in the script.

## Edit text on the picture

Double-click any text or caption in the preview to change its words right on the picture; press Enter (or click elsewhere) to save them into the script, Esc to cancel, and Shift+Enter for a new line. This works when the words are written as a quoted string in the `text("...")` call; for words that come from a variable, a template or a captions file, edit the script instead.

## Fonts

Click a `text(` or `caption(` call in the code, or open the clip in the Motion tab, and use the font row to choose from the font files beside your script and every font installed on this Mac; type to narrow the list, click or press Enter to apply, Esc to close. Picking writes `font: "Name"` into that call's options (adding the options if there are none, and replacing a variable in that call only), and "default" removes it.

## Problems

A value that cannot work gets a red squiggle. Hover it to read why.

A line that will run but is probably a mistake gets an orange squiggle instead. Hover it to read why. These are marked:

- a loop with nothing inside it that breaks out, such as `while (true)` or `for (;;)`
- a loop whose test nothing inside it changes, such as `while (i < 10)` with no line that changes `i`
- a function that calls itself every time it runs
- on a saved script, a line whose value was changed to fit: a colour value outside its range, or a `.for()` longer than its trim or its repeats

```js
clip.trim(5, 2)          // trim start must be before its end
clip.temperature(250)    // temperature takes -100 to 100
clip.trim(0, 99)         // the file is only 39.67 s long
```

A bracket with no partner is marked as you type.

```js
stack(                   // this ( is never closed
```

A file that does not exist, or a line that fails when the script runs, is marked on save. The status bar shows the error with its line.

```js
clip.tirm(0, 1)          // tirm is not a clip method: check the spelling, or the script may need a newer Origami
```

A method called on a value that is not there is marked on the line where the method is written, wherever that is: at the top of the script, inside a function, or on a later line of a chain. The same goes for names taken out of nothing, as in `const { size } = missing`, and for a name that is not defined.

```js
const title = clips.find(c => c.wide)   // finds nothing
title
  .for(3)                // line 3: TypeError: cannot convert 'null' or 'undefined' to object
```

## Hover info

Rest the pointer on a name to see what it is.

- A method or function: its arguments and what it does.
- A variable: its kind and what it accepts.

| Kind | Made by | Accepts |
|---|---|---|
| Video | `video` | timing, sound, placement, colour |
| Audio | `sound` | timing and sound. No picture, so no colour |
| Shape | `image`, `color`, `rect`, `line`, `path` | timing, placement, colour. No source to trim |
| Text | `text`, `caption`, `captions` | the same as a shape, plus `shown` and `each` |
| Group | `cat`, `stack` | everything; it applies to each clip inside. Only a group takes `merge` |

Autocomplete only offers the methods a kind accepts.

- A video also shows its length, its size and whether it has sound. A sound shows its length.
- On `title.pos`, `title.scale`, `title.rotate` or `title.opacity` given as a value, it says that the value [follows](motion.html#connections) that clip.
- Triple-click a line that loads or uses a video or sound to open a small player for it: a play button and a bar to drag. Esc closes it.

## Search

cmd+f or ctrl+f opens search in the code pane. Typing jumps to the first match. Enter goes to the next, shift+enter to the previous, esc closes.

- cmd+g, the down arrow and the › button also go to the next match. The up arrow and ‹ go to the previous. The bar shows which match you are on, such as 2/7.
- Three switches narrow the search: `Aa` matches capitals exactly, `wd` matches whole words only, and `.*` reads the text as a regular expression. A pattern that cannot be read turns red.
- Click in the code to type there while the bar stays open. Click the bar, or press cmd+f, to type in the search again.

When the text is exactly a clip's name, the timeline also jumps to that clip.

```js
clip_6
// selects clip_6 in the code and moves the playhead to it
```

## Folding

Click a gutter arrow to hide a block or a run of definitions. cmd+opt+[ folds at the caret, cmd+opt+] unfolds.

## Layout

Drag the edge between panes to resize. cmd+= and cmd+- change the code size. cmd+0 resets the panes, the code size and the timeline's zoom.

The ⋯ menu in the timeline bar has the same as buttons: zoom in, zoom out, full screen, bigger code, smaller code, reset layout, export, and the preview row.

When the left pane is too narrow for the whole timeline bar, the bar leaves out what does not fit, in this order: the timecode (the status bar still shows it), then undo, redo, delete and the microphone, then the speed, T, ✎ and +. The tabs, the transport buttons, the record button and ⋯ always stay, and everything comes back when the pane is wide enough.

## Timeline

The Timeline tab shows every clip as a bar: pictures in the lanes above, sound below. A video with sound has a bar in both.

- Drag the ruler to move the playhead, or double-click empty space.
- Click a clip to select it. The code scrolls to it, sideways too when its line is long, and outlines the clip's own code, such as `song.at(3.6)` inside a longer `stack(...)` line. Clicking a line of code moves the playhead to the clip on that line.
- Drag a clip to move it. This writes `.shift(...)`. It snaps to the edges of other clips, the start and the playhead; hold cmd while you drag to move it freely instead. Esc while you drag puts the clip back; any other key ends the drag where it is, as one undo step, and then does its work.
- A thin bar in the clip's colour marks the code of every clip under the playhead, where it is made and where it is used.
- Drag an edge to trim it. This writes `.trim(...)` on a video or sound and `.for(...)` on anything else. A clip is never shorter than 0.04 seconds. A video or sound that also had a `.for(...)` loses it, so the clip is exactly as long as you dragged it. A clip that is looped and then cut short, as in `.loop(3).for(2.5)`, stays as it is and the status bar asks you to edit the script.
- Scroll to zoom, and scroll sideways to move along, up to a fifth of the view past the end. When there are more lanes than fit, scrolling moves through the lanes and cmd+scroll zooms.
- The ↩, ↪ and ✕ buttons in the timeline bar undo, redo and delete the selected clip.
- The + menu adds `text("text")` or `caption("caption")` at the playhead for 3 seconds, with the caret in the words so you can type over them.
- Drag video, sound, picture or `.srt` files from Finder onto the timeline to add them where you let go. While you hold them over it, a blue line shows the time, and a dashed outline of each file, as long as the file, sits in the lane it will land in: the first lane of its kind with room for it, or a new lane lit blue. The line turns red when none of the files can go on the timeline. Each file becomes a line such as `const drums = sound("drums.mp3")` below the script's other files and `drums.at(4.2)` in its `stack`, named after the file without clashing with a name the script already uses. A picture stays for the New text clip length from Settings. Files in the script's folder are written relative to it, others by their full path. cmd+z removes the whole drop.

Right-click a clip (a two-finger click) for a menu. The keys work on the selected clip while you are not typing in the code.

| Item | Key | What it does |
|---|---|---|
| Split at playhead | s | cuts a clip in two at the playhead: a video or sound by trimming each part, text, a picture, a colour or a shape by giving each part its own `.for` |
| Cut | cmd+x | copies the clip's code and removes it |
| Copy | cmd+c | copies the clip's code |
| Paste at playhead | cmd+v | adds the copied clip to the script's `stack`, starting at the playhead |
| Duplicate | cmd+d | adds a copy right after the clip |
| Delete | delete | removes the clip from the script |

Every one of these rewrites the script and saves it, and cmd+z undoes it, as do moving and trimming a clip by dragging it. They work on a clip that shares its line with others, such as `stack(intro, song.at(3.6))`, by rewriting only that clip's own call. Moving and trimming also work on a clip whose call runs over several lines or has a comment after it, and on a clip made once inside a helper call, a list or a matte: the `.shift`, `.trim` or `.for` is written at that clip's own call. When a change cannot be written safely, the script is left alone and the status bar says why. A clip that one call makes several times, such as one made in a loop, cannot be moved or trimmed alone: the note names the line and how many clips it makes, and asks you to write the clip out on its own. The menu items say the line holds more than the clip when its call is broken across lines inside its parentheses or sits inside another clip's call, as a matte does. A video or sound held with `.for` cannot be split, and the last clip left cannot be removed.

## Playback

Space plays and pauses. The left and right arrows step one frame. The timeline bar has the same as buttons: |◀, ▶ and ▶|.

- The speed button beside them switches between 1x, 2x and 0.5x.
- Click the time at the right end of the bar to copy it in seconds, ready to paste into `at` or `trim`.
- `:set loop` plays in a loop. See [Commands](#commands).
- If a video or sound file is moved or deleted after the script was read, playing from then on stops where the playhead is, and the status bar names the clip's line. Playback already running when a file goes keeps going until the next play, seek or loop.

## Voiceover

The red dot in the timeline bar records your voice from the playhead while the video plays. Space, or a click on the stop square, keeps the take. Esc discards it.

A kept take is saved as `voice/take-1.wav` beside the script, then `take-2.wav` and so on, and added to the script at the time you started:

```js
const voice_1 = sound("voice/take-1.wav")
// and voice_1.at(2.5) inside the script's stack
```

The microphone button at the left of the bar picks the input. A take of pure silence is not added: allow the microphone for Origami in System Settings, Privacy & Security. cmd+z removes a take from the script.

If the take's file can no longer be written while you record, for example because the disk is full, the recording stops by itself and the status bar says "recording stopped". What was recorded up to then is kept and added to the script like any other take; when nothing was recorded, nothing is added.

## Full-screen preview

The corner icon above the preview, `f`, or View › Full-screen Preview fills the window with the picture. Move the mouse to show a bar with play, the time and a line to drag the playhead along. It hides again after two seconds. Space and the arrows still work. Esc, `f` or the icon in the bar goes back.

## Keyboard mode

The left end of the status bar shows the mode. Origami starts in `-- MOUSE --`, where everything above works. Vim mode is off until you turn it on in [Settings](#settings). With it on, press esc with nothing else open, or click the mode, for `-- NORMAL --`: the timeline is driven with vim-style keys and the mouse no longer edits. `i` or another click goes back.

| Key | What it does |
|---|---|
| `h` `l` | one frame back, forward |
| `H` `L` | one second back, forward |
| `w` `b` | next, previous clip edge |
| `0` or `gg`, `$` or `G` | start, end |
| `j` `k` | pick which of the clips under the playhead is selected |
| `<` `>` | move the selected clip one frame earlier, later |
| `x` | delete the selected clip |
| space | play, pause |
| `m` + letter, `'` + letter | set a mark at the playhead, jump to it |
| `v` | start a range at the playhead. `v` again or esc drops it |
| `y` | copy the selected clip as code, such as `intro.trim("0:02.00", "0:05.00")`. With a range, only that part |
| `gd` | open the script at the clip's line in `$EDITOR`, or Zed |
| `/` | search clip names. Enter jumps to the next clip whose name holds the text, then `n` and `N` go to the next and previous |
| `za` `zM` `zR` | fold at the clip's line, fold all, unfold all |
| `t` | the [type tool](#type-tool) |
| `c` | a [comment](#comments) |
| `.` | run the last command again |
| `:` | type a [command](#commands) |

A number first repeats a move: `5l` is five frames forward, `3w` three clip edges.

## Commands

Press `:` in either mode, type a command and press enter.

| Command | What it does |
|---|---|
| `:1:05` or `:goto 1:05` | moves the playhead to that time |
| `:f 1800` | moves the playhead to that frame |
| `:e other.js` | opens another script in the same folder |
| `:set loop` | plays in a loop: between marks `a` and `b` when both are set, the whole video otherwise. `:set noloop` stops looping |
| `:export name.mp4` | exports at the timeline's size. See [Menus](#menus) |
| `:export --dry-run` | writes the ffmpeg command to `export.sh` instead of exporting |
| `:history`, `:history clear` | see [History](#history) |
| `:ir` | writes the timeline as JSON to `.origami/ir.json` in the project folder |
| `:help` | shows a sheet of keys. Esc closes it |
| `:q` | closes the window, and quits Origami when it is the last one. With unsaved changes it says so, and `:q!` closes without saving |

## Projects

A project is a folder with a script in it, usually `edit.js`, and its media beside it. Origami shows a project by its folder's name, and a script with any other name by its own.

Each window holds one project. Click the project's name at the top left of the window for a list of this window's project and the ones opened recently. Clicking another opens it in a new window, or brings forward the window that already has it, and Open… at the bottom picks any script to open in a new window. Closing a window closes its project; closing the last one quits Origami.

Opening Origami with no script shows the launch screen: New project, Open…, Docs, and the projects you opened last. The line under the name is the version you are running. Clicking it opens that version's release on GitHub. It turns blue when a newer one is out, and a click opens the download page.

- **New project** (cmd+n) asks for a name and a location, starting in `~/Movies/Origami`. Create makes a folder with that name, puts a starter `edit.js` in it and opens it. A folder that already has an `edit.js` is refused.
- **Open…** (cmd+o) opens any `.js` script in place of the window's project. So does double-clicking a `.js` file in Finder (or Open With › Origami), File › Open Recent, and a path given when starting the app: `origami-app edit.js`. A script already open in another window brings that window forward instead.
- A script that cannot be read as text, or is over 16 MB, is not opened, and Origami says why.

## Saving

Click in the code to type. What you type is not saved, and the picture does not change, until cmd+s. Esc leaves the code. Everything done with the mouse saves by itself: sliders, timeline drags, the tools and the Motion tab.

- When a save cannot be written, such as onto a full disk or a read-only file, the status bar says why and the code stays on screen as unsaved.
- Opening another script, closing the window or quitting with unsaved changes asks first: Save, Discard or Cancel. Quitting asks in each window that has unsaved changes.
- You can edit the script in another editor while Origami is open. When the file changes on disk, Origami loads it and the picture follows. If you also have unsaved changes in Origami, it merges the two: changes to different lines are both kept, and your code stays unsaved.
- Where you and the other program changed the same lines, the code shows both, your lines tinted blue and marked current change, the incoming ones green and marked incoming change, and the tab says how many conflicts are left. A bar above the code takes them one at a time: accept current keeps your lines, accept incoming takes the ones from disk, accept both keeps the two. Accept all current and accept all incoming settle every conflict at once: the first saves your code over the file, the second drops your unsaved changes. Until the last one is settled the code cannot be edited and the picture shows the file on disk. If the file changes again meanwhile, the merge starts over from your unsaved code and the new file.
- If the file is deleted or cannot be read while you have unsaved changes, the bar asks: keep mine or use disk.
- Unsaved code survives a crash, a force quit and a power cut. The next time you open the script, it comes back with the same keep mine / use disk bar.

## History

Every save keeps a version of the script on your Mac, so you can see what changed and bring an earlier version back.

Open the list with the ↺ button at the right end of the code pane's header, cmd+y, File › History… or `:history`. It drops down above the code, newest first, grouped by day: Today, Yesterday, then the date. Each row shows when (just now, 12 min ago, then the time), what changed, and how many lines were added (green) and removed (red). The newest is marked current unless the code on screen has unsaved changes. A change to the numbers in one call on a named clip reads like `dome · temperature -4 → -10` or `camp · trim 12, 18 → 12, 20`; any other change shows its first changed line, a restore reads `↺ restored 11:31`, and text another program wrote into the script while you had unsaved changes reads `changed on disk`.

Click a version, or move with j and k (or the arrow keys) and press enter, to compare it with the code on screen, saved or not. Red lines are only in that version, green lines came after it with their line number, the rest is dimmed, and long unchanged stretches fold to `⋯ 12 unchanged lines`. `]c` and `[c` (or ↑ and ↓ in the bar) jump between changes, `← back` or esc returns to the list, and esc again closes it.

**Restore this version** (or r) puts that version back into the script and saves it as a new version on top; the list stays open. Nothing is lost: the code that was on screen is kept as a version first, even if it was not saved, and cmd+z undoes the restore. While the file has changed on disk, pick keep mine or use disk first.

- **When.** A version is kept on every save: cmd+s, Save when Origami asks about unsaved changes, and every edit that saves by itself, such as a slider, a timeline drag or the type tool. A save that changes nothing keeps nothing. Saves less than a minute apart that change the same lines become one version, so a whole slider drag is one entry showing where it started and where it ended. Choosing use disk after the file changed on disk keeps the code on screen as a version first.
- **Where.** In `~/Library/Application Support/Origami/history`, in a folder named from the script's path, readable only by your account. Never in the project folder, so versions do not travel with a shared project. The folder records the script's path; a folder that names another script, such as one copied in by hand, is left alone, and that script keeps no versions. Each version is flushed to disk in the background right after its save, so a power cut loses at most the versions still being written.
- **Removing.** A version keeps everything that was in the script when it was saved, including text you later delete, such as a pasted password, for up to a year, and the folder records the script's path. To remove a script's versions, click clear at the bottom of the list and then remove, or type `:history clear` and answer Remove; both ask first, because this cannot be undone. To remove them by hand, quit Origami and delete its folder in `~/Library/Application Support/Origami/history` (the `path` file in each folder names its script), or the whole `history` folder.
- **How long.** Everything from the last 7 days; then the last version of each hour up to 30 days; then the last version of each day up to a year. Older versions are removed, and each script keeps at most about 50 MB, dropping the oldest first. The thinning happens the first time a script is saved after Origami opens.

## Settings

Origami › Settings… (cmd+,), or the gear at the top right of the window, opens the settings page in place of the editor. Pick a group on the left, or type to search every setting and shortcut by name. Changes apply and save as you make them; esc or Back closes the page. Each group has Reset this page, and General has Reset all settings.

| Group | Settings |
|---|---|
| General | Check for updates on launch, share usage and crash reports, the folder and frame rate new projects start with, remember the window size, position and layout |
| Editor | Vim mode, font size, tab width, line numbers, autocomplete, fold long blocks on open |
| Timeline | Snapping, loop playback, whether the scroll wheel zooms or pans, thumbnails, waveforms, how long new text and dropped pictures stay on screen |
| Preview | Default quality, proxy files while scrubbing, frame cache memory, clear the media cache |
| Audio | Output device, microphone |
| Export | The format, quality, resolution and audio choice the Export dialog starts with, and which ffmpeg to use |
| Files | Reload when the script changes on disk, merge disk changes into unsaved code, history size, clear every project's saved versions |
| Agent | Up to 8 agents that called in the last minute, the port, and the setup command |
| Plugins | Download, update or remove the 3D objects plugin that draws [models](space.html#model) |
| Keyboard | The key for each command |

- **Shortcuts.** In Keyboard, click a shortcut and press the new keys; esc cancels. Commands that work while you type in the code (save, find, fold, text size, new, open, export, history, settings, duplicate) need cmd in the shortcut; play, step, full screen, split, delete and the type and comment tools take one key without it. If another command has the keys, Origami asks before taking them from it: Use here instead takes them, and Use here, then set… takes them and goes straight on to recording new keys for the command that lost them. Keys Origami keeps for itself, such as cmd+q and cmd+c, are refused. A blue dot marks a changed shortcut, with Reset beside it. These pages show the keys Origami starts with; the help sheet (`:help`) adds a line naming every shortcut you changed.
- **Per script.** A script's own `settings({ fps, preview, proxy })` wins over the defaults here. Preview quality from Settings is used when the script says `"auto"` or nothing, and proxies are used only when both allow them.
- **Next launch.** A different ffmpeg and a different agent port take effect the next time Origami opens. The ffmpeg you pick needs `ffprobe` in the same folder, or Origami looks for ffprobe as before.
- **Reloading off.** When a script changes on disk, the code stays as it is and a bar above it asks whether to keep yours or use the file's.
- **Where.** In `~/Library/Application Support/Origami/settings.json`, a plain file you can also edit by hand while Origami is closed. A value Origami cannot read goes back to its default and the rest are kept. If the whole file is not valid JSON, Origami moves it aside as `settings.broken.json` and starts from the defaults.

## Menus

Every command is also in the menu bar, with its shortcut.

| Menu | Items |
|---|---|
| Origami | About Origami, Check for Updates…, Settings… (cmd+,), Share Usage and Crash Reports, Hide Origami (cmd+h), Hide Others (cmd+opt+h), Quit Origami (cmd+q) |
| File | New (cmd+n), Open… (cmd+o), Open Recent, Save (cmd+s), History… (cmd+y), Export… (cmd+shift+e), Close Window (cmd+w) |
| Edit | Undo (cmd+z), Redo (cmd+shift+z), Cut (cmd+x), Copy (cmd+c), Paste (cmd+v), Duplicate (cmd+d), Select All (cmd+a), Find (cmd+f) |
| View | Full-screen Preview (f), Bigger Text (cmd+=), Smaller Text (cmd+-), Actual Size (cmd+0), Fold (cmd+opt+[), Unfold (cmd+opt+]) |
| Window | Minimize (cmd+m), Zoom |
| Help | Origami Docs, What's New, Copy Agent Setup Command, Report a Bug…, Show Crash Log |

- Cut, Copy and Paste work on text while the caret is in the code, and on the selected clip otherwise. Duplicate works on the selected clip.
- About Origami shows the version, the copyright, the licence and a button for the third-party notices. Report a Bug… opens a message to support@origami.video in your mail app with the Origami and macOS versions filled in, and Show Crash Log shows `~/Library/Logs/Origami` in Finder: see [Troubleshooting](troubleshooting.html). Help › Origami Docs opens these pages, and What's New opens the changelog. Copy Agent Setup Command copies the line that connects a coding agent to Origami: see [Agents](using-an-agent.html).
- Check for Updates… says whether a newer version is out, with a Download button, or "Could not check for updates" when it cannot reach origami.video. Origami also checks when it opens, unless Check for updates on launch is switched off in Settings. When the version you run is no longer supported, an alert says so each time it opens, with Download and Later; Origami keeps working either way. Starting it with `ORIGAMI_NO_UPDATE_CHECK=1` set skips the check.
- Share Usage and Crash Reports turns anonymous usage and crash reports on or off; a tick shows they are on. The launch screen asks once, Yes or No thanks, and nothing is sent before a yes. Starting Origami with `ORIGAMI_NO_TELEMETRY=1` set turns them off and hides the question and the menu item. [Privacy](privacy.html) lists exactly what is sent.

Export… (also ⋯ › export) opens the export dialog. It picks where to save, the resolution (the timeline's size, 4K, 1080p or 720p), the format (H.264, HEVC, or ProRes 422 saved as .mov), the quality (High, Standard or Small), the range (the whole timeline or the selected clip) and whether to include audio. ProRes has one quality. The dialog shows the size it expects the file to be. In a short window the choices scroll and the buttons stay in view. Enter exports, Esc cancels, and the choices are remembered for the script, except the range, which always opens on the whole timeline so that a clip selected later is never exported alone by surprise. They are kept in `~/Library/Application Support/Origami/export`, so they never travel with a shared project. The export is written to a hidden file beside the destination and moved into place when it finishes, so a failed or cancelled export leaves any file that was already there untouched, and the hidden file is removed even if Origami is force-quit or crashes mid-export. If the file already exists, Origami asks first: Replace writes over it, Keep Both saves the new export next to it as `name 2.mp4`, and Cancel goes back to the dialog. 4K draws text and shapes at full size, so names and captions stay sharp; video is scaled up from the clips. A size that would draw any clip over 16384 pixels on a side, or over 64 million pixels in all when that is more than the whole frame, is refused with the clip's line; pick a smaller size or make the clip smaller. A `rect`, `line`, `path`, `star`, `image` or `color` in 3D that casts no shadow is not refused for its size: it is drawn at the size it shows, softer where that is over the limit. `:export name.mp4` still exports straight away at the timeline's size, asking the same question first when that file already exists, and `:export --dry-run` asks it before replacing an `export.sh`. The ffmpeg command in `export.sh`, like the one `origami render --dry-run` prints, reads the pictures of plain text and shapes from a folder named `origami-` and two numbers in the Mac's temporary folder (`$TMPDIR`), written when the command was made. Origami leaves that folder alone so the command still works later; delete it once you have run the command. A timeline with no such pictures leaves no folder.

- While the script has an error, Export… and `:export` first show the error and ask whether to export the last version that worked.
- One export runs at a time. Its progress shows in the status bar, and quitting while it runs asks first.
