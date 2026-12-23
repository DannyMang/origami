# Editor

The Origami window shows the picture at the top left, the timeline under it and your script on the right. A change on the picture or the timeline rewrites the script, and a saved change to the script redraws the picture.

1. Press cmd+n, type a name and press Enter. A new project opens with a white picture 5 seconds long.
2. Drag a video from Finder onto the timeline.
3. Press Space to play.
4. Press cmd+shift+e, then Enter, to export.

All keys are listed under [Shortcuts](#shortcuts).

## Projects

A project is a folder with a script in it, usually `edit.js`, and its media beside it. Origami shows a project by its folder's name, and a script with any other name by its own.

Opening Origami with no script shows the launch screen: New project, Open…, Docs, and up to 6 projects you opened last.

- **New project** (cmd+n) asks for a name and a location. The location starts at `~/Movies/Origami`, then at the last one you used. Create makes a folder with that name, puts a starter `edit.js` in it and opens it. A folder that already has an `edit.js` is refused.
- **Open…** (cmd+o) opens any `.js` script in this window, in place of its project. So does double-clicking a `.js` file in Finder (or Open With › Origami), File › Open Recent, and a path given when starting the app: `origami-app edit.js`.
- **The project's name** at the top left of the window lists this project and the ones opened recently. Clicking another opens it in a new window. Open… at the bottom of the list also opens a new window.

Each window holds one project. A script already open in another window brings that window forward instead. Closing a window closes its project, and closing the last one quits Origami.

A script that cannot be read as text, or is over 16 MB, is not opened, and Origami says why.

The line under the name on the launch screen is the version you are running. Click it to open that version's release on GitHub. It turns blue when a newer one is out, and a click then downloads the new version. After a crash, a line below it starts a [bug report](troubleshooting.html#report-a-bug).

## Playback

Space, the ▶ button, or a click on the picture plays and pauses. A click on text, a shape, or a video or image that is scaled or placed selects it instead: see [Drag in the preview](motion.html#drag-in-the-preview).

- The left and right arrows step one frame, as do |◀ and ▶|.
- The speed button beside the red dot steps through 1x, 2x and 0.5x.
- Click the time at the right end of the timeline bar to copy it in seconds, ready to paste into `at` or `trim`.
- To play in a loop, switch on Loop playback in [Settings](#settings) or type `:set loop`. See [Commands](#commands).
- To make the preview sharper or faster, pick auto, full, half or quarter beside preview in the ⋯ menu. This writes `settings({ preview })` in the script; auto removes it.

If a video or sound file is moved or deleted after the script was read, playing from then on stops where the playhead is, and the status bar names the clip's line. Playback already running when a file goes keeps going until the next play, seek or loop.

## Full-screen preview

Press `f`, click the corner icon above the preview, or pick View › Full-screen Preview to fill the window with the picture. Move the mouse to show a bar with play, the time and a line to drag the playhead along. It hides again after two seconds. Space and the arrows still work. In `-- NORMAL --` [mode](#keyboard-mode) only Space does. Esc, `f` or the icon in the bar goes back.

## Timeline

The Timeline tab shows every clip as a bar: pictures in the lanes above, sound below. A video with sound has a bar in both. The [Motion](motion.html#motion-tab) and [Graph](motion.html#graph-tab) tabs beside it show how clips are animated.

| To | Do this | Written in the script |
|---|---|---|
| Move the playhead | drag the ruler, or double-click empty space | |
| Select a clip | click it | |
| Move a clip | drag it | `.shift(...)` |
| Trim a clip | drag an edge | `.trim(...)` on a video or sound, `.for(...)` on anything else |
| Add text or a caption | + menu | `text("text")` or `caption("caption")` at the playhead, for 3 seconds |
| Add files | drag them from Finder | see [Add files](#add-files) |
| Zoom | scroll, or cmd+scroll when there are more lanes than fit | |
| Move along | scroll sideways, up to a fifth of the view past the end | |
| See more lanes | scroll, when there are more than fit | |

- A dragged clip snaps to the edges of other clips, the start and the playhead. Hold cmd while you drag to move it freely.
- Esc while you drag puts the clip back. Any other key ends the drag where it is, as one undo step, and then does its work.
- A clip is never shorter than 0.04 seconds. Trimming a video or sound removes its `.for(...)`, so the clip is exactly as long as you dragged it.
- Selecting a clip scrolls the code to it, sideways too when its line is long, and outlines the clip's own code, such as `song.at(3.6)` inside a longer `stack(...)` line. Clicking a line of code moves the playhead to the clip on that line.
- A thin bar in the clip's colour marks the code of every clip under the playhead, where it is made and where it is used.
- The + menu puts the caret at the start of the new words. Type yours, delete the old ones and press cmd+s.

The ↩, ↪ and ✕ buttons in the timeline bar undo, redo and delete.

## Cut, copy and split clips

Right-click a clip (a two-finger click) for this menu, or use the [keys](#shortcuts) while you are not typing in the code.

| Item | What it does |
|---|---|
| Split at playhead | cuts a clip in two at the playhead: a video or sound by trimming each part, text, a picture, a colour or a shape by giving each part its own `.for`. Each part must be at least 0.04 seconds |
| Cut | copies the clip's code and removes it |
| Copy | copies the clip's code |
| Paste at playhead | adds the clip last copied in this window to the script's `stack`, starting at the playhead |
| Duplicate | adds a copy right after the clip |
| Delete | removes the clip from the script |

The keys act on the clip you clicked. Moving the playhead drops that selection, and the keys then act on the lowest clip under the playhead. To split a clip that lies over others, move the playhead first, click the clip, then press `s`.

Each of these rewrites the script and saves it, as do moving and trimming, and cmd+z undoes it. They rewrite only the clip's own call, so a clip that shares its line with others, such as `stack(intro, song.at(3.6))`, works too. Moving and trimming also work on a call that runs over several lines or has a comment after it, and on a clip made once inside a helper call, a list or a matte.

When a change cannot be written safely, the script is left alone and the status bar says why:

- One call makes several clips, such as one in a loop. The message names the line and how many clips it makes. Write the clip out on its own to change it alone.
- The clip's call is broken across lines inside its parentheses, or sits inside another clip's call, as a matte does. The menu items then say the line holds more than the clip.
- The code has unsaved lines added or removed. Press cmd+s first.
- A clip that is looped and then cut short, as in `.loop(3).for(2.5)`, cannot be trimmed by dragging.
- A video or sound held with `.for` cannot be split.
- The last clip left cannot be removed.

## Add files

Drag video, sound, picture or `.srt` files from Finder onto the timeline and let go where they should start.

- A blue line shows the time. A dashed outline of each file, as long as the file, sits in the lane it will land in: the first lane of its kind with room for it, or a new lane lit blue. The line turns red when none of the files can go on the timeline.
- Each file becomes a line such as `const drums = sound("drums.mp3")` below the script's other files and `drums.at(4.2)` in its `stack`. It is named after the file, without clashing with a name the script already uses.
- A picture stays for the New text clip length from [Settings](#settings), 3 seconds to start with.
- Files in the script's folder are written relative to it, others by their full path.
- cmd+z removes the whole drop.

## Code

Click in the code to type. The picture does not change until you save with cmd+s. Esc leaves the code, so that keys such as Space and `s` work on the video again.

Tab adds 2 spaces, or the tab width from [Settings](#settings). Double-click selects a word and triple-click a line.

## Autocomplete

A list of matching names opens under the caret as you type. It lists only what Origami has. Up and down move, Enter or Tab accepts, Esc closes.

| Where you type | What it lists |
|---|---|
| After a dot on a clip | the methods that kind of clip accepts: `trim`, `speed`, `temperature`, ... |
| At the start of a word | clip functions (`video`, `sound`, `text`, `cat`, `stack`, ...) and the variables defined in the file |
| `video("`, `sound("`, `image("`, `model("`, `captions("` | files in that folder |
| `look("`, `inputLut("` | `.cube` files, and the looks of any Premiere Pro installed on this Mac |
| `font: "` | the font files beside the script or in `fonts/`, and every installed font |
| `align: "` | `left`, `center` and `right` |
| After a clip's name and a dot, inside `pos(`, `scale(`, `rotate(`, `rotateX(`, `rotateY(`, `depth(`, `opacity(`, `shown(`, `add(` or `mul(` | the properties that can be [followed](motion.html#connections), such as `pos.x` and `opacity` |

```js
clip.te
//    temperature  amount
```

## Hover info

Rest the pointer on a name to see what it is. Click the note to copy it.

- A method or function shows its arguments and what it does.
- A variable shows its kind and what it accepts. A video also shows its length, its size and whether it has sound. A sound shows its length.
- `title.pos`, `title.scale`, `title.rotate`, `title.opacity`, `title.depth`, `title.rotateX` or `title.rotateY` given as a value says that the value [follows](motion.html#connections) that clip.

| Kind | Made by | Accepts |
|---|---|---|
| Video | `video` | timing, sound, placement, colour |
| Audio | `sound` | timing and sound. No picture, so no colour |
| Shape | `image`, `color`, `rect`, `line`, `path`, `star`, `model`, `camera`, `light`, `empty` | timing, placement, colour. No source to trim |
| Text | `text`, `caption`, `captions` | the same as a shape, plus `shown` and `each` |
| Group | `cat`, `stack` | everything; it applies to each clip inside. Only a group takes `merge` |

Triple-click a line that loads or uses a video or sound to open a small player for it: a play button and a bar to drag. Esc closes it.

## Problems

A mistake gets a red squiggle. Hover it to read why.

```js
clip.trim(5, 2)          // trim start must be before its end
clip.temperature(250)    // temperature takes -100 to 100
clip.trim(0, 99)         // the file is only 39.67 s long
stack(                   // this ( is never closed
```

These are marked as you type. A number outside its range does not stop the script: once saved, it runs with the nearest value the method takes.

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

An orange squiggle marks a line that can run but is probably a mistake:

- a loop with nothing inside it that breaks out, such as `while (true)` or `for (;;)`
- a loop whose test nothing inside it changes, such as `while (i < 10)` with no line that changes `i`
- a function that calls itself every time it runs
- on a saved script, a line whose value was changed to fit: a colour value outside its range, or a `.for()` longer than its trim or its repeats

## Search

cmd+f or ctrl+f opens search in the code pane, and Esc closes it. Typing jumps to the first match, and the bar shows which one you are on, such as 2/7.

- Next match: Enter, cmd+g, the down arrow or ›. Previous: shift+Enter, cmd+shift+g, the up arrow or ‹.
- `Aa` matches capitals exactly, `wd` matches whole words only, and `.*` reads the text as a regular expression. A pattern that cannot be read turns red.
- Click in the code to type there while the bar stays open. Click the bar, or press cmd+f, to type in the search again.
- When the text is exactly a clip's name, such as `clip_6`, the playhead also moves to that clip.

## Folding

Click a gutter arrow to hide a block or a run of definitions. cmd+opt+[ folds at the caret, cmd+opt+] unfolds. When a script opens, runs of 8 or more definitions or comment lines start folded; Fold long blocks on open in [Settings](#settings) turns that off.

## Saving

cmd+s saves the code you type. Everything done with the mouse saves by itself: sliders, timeline drags, the tools and the Motion tab. That writes the whole script, including code you typed and had not saved.

- When a save cannot be written, such as onto a full disk or a read-only file, the status bar says why and the code stays on screen as unsaved.
- Opening another script in the window, closing it or quitting with unsaved changes asks first: Save, Discard or Cancel. Quitting asks in each window that has unsaved changes.
- Unsaved code survives a crash, a force quit and a power cut. The next time you open the script, it comes back with a bar that asks: keep mine saves it, use disk drops it.

## Edit in another program

You can edit the script in another editor, or let an [agent](using-an-agent.html) do it, while Origami is open. When the file changes on disk, Origami loads it and the picture follows.

If you also have unsaved changes in Origami, it merges the two. Changes to different lines are both kept, and your code stays unsaved. Where both changed the same lines, the code shows both: yours tinted blue and marked current change, the others green and marked incoming change. A bar above the code settles them:

| Button | What it does |
|---|---|
| accept current | keeps your lines in this conflict |
| accept incoming | takes the lines from disk |
| accept both | keeps the two |
| accept all current | settles every conflict and saves your code over the file |
| accept all incoming | settles every conflict and drops your unsaved changes |

Until the last conflict is settled the code cannot be edited and the picture shows the file on disk. The top of the code pane says how many are left. If the file changes again meanwhile, the merge starts over from your unsaved code and the new file.

If the file is deleted or cannot be read while it is open, your code stays on screen and the bar asks: keep mine or use disk.

## Click controls

Hover a call that takes numbers and it underlines. Click it to open its controls. Dragging rewrites the numbers in the script and the preview follows. Esc or a click outside closes them. cmd+z undoes one whole drag.

```js
clip.temperature(-10)
//   click, then drag the slider from -100 to 100
```

| Value | Control | Calls |
|---|---|---|
| Number | slider | `speed`, `volume`, `scale`, `opacity`, `rotate`, `rotateX`, `rotateY`, `depth`, `shown`, `pos`, `trim`, `fade`, text and caption `size`, `look` intensity, every colour slider, `displace` amount (0 to 100 pixels) and size |
| Hue and amount | colour wheel, plus sliders | `shadowTint`, `highlightTint`, `wheel` |
| Points | curve pad | `curve`, `hueVsSat`, `hueVsHue`, `hueVsLuma`, `lumaVsSat`, `satVsSat` |
| Colour | a square with saturation across and brightness down, a hue slider, a row of swatches (white, black and the eight colours picked last) and a strength slider for how solid it is | any hex colour: `color`, the `color` and `background` options, `duotone`, `hslSecondary` key |

- On a curve pad, drag a point to move it, click empty space to add one, and double-click a point to remove it. The last two points stay. The pad is coloured by what it acts on: a hue strip for the hue curves, grey for luma, grey to vivid for saturation, and red, green or blue for those channels.
- `trim` slides up to the length of the file and `fade` up to the length of the clip, so they need a clip that is on the timeline.
- A time written as `"0:10"` becomes seconds once you drag it.
- These get no control: a variable, a sum, keys, or a value that follows another clip.
- `loop`, `for`, `at` and `shift` have no range to slide over. Type the number, or drag the clip on the [timeline](#timeline).

You cannot yet pick a colour from the preview, or scrub frames to set a time.

## Type tool

Click the T beside the speed button, or press `t`, then click anywhere in the picture and type. Enter saves the words, Esc removes the new text.

Origami adds `text("text").at(<playhead>).for(3).pos(x, y)` to your script, with the top-left corner at the spot you clicked. The 3 seconds is the New text clip length in [Settings](#settings). To change the text later, click its call for the size slider and colour, or drag it in the preview.

## Edit text on the picture

Double-click any text or caption in the preview to change its words. Enter or a click elsewhere saves them into the script, shift+Enter starts a new line, and Esc cancels.

This works when the words are a quoted string in the `text("...")` call. For words that come from a variable, a template or a captions file, or a call that makes several texts, edit the script instead.

## Fonts

Click a `text(` or `caption(` call in the code, or open the clip in the [Motion tab](motion.html#motion-tab), and click the font row. It lists the font files beside your script or in `fonts/`, and every font installed on this Mac.

Type to narrow the list, click a font or press Enter for the first match, Esc to close. Picking writes `font: "Name"` into that call's options, adding the options if there are none and replacing a variable in that call only. "default" removes it.

## Pen tool

Click the ✎ beside the T, then click points around a shape in the picture. Click the first point again, after at least three, to close it. Esc, or the ✎ again, cancels.

To draw a line instead of a shape, press Enter or double-click after at least two points. The path is then written with `width: 4`, which leaves it open and draws the line through the points.

Origami writes the shape above the script's last statement as a [path](video.html#path) named `shape`, then `shape2` and so on, as one undo step:

```js
const shape = path([
  [0.25, 0.25], [0.75, 0.25], [0.5, 0.75],
], { curve: true })
```

The shape is not shown until you use it: add it to a `stack`, or use it as a [matte](arranging.html#matte) with `clip.matte(shape)`.

Double-click the shape's name in the script to outline it on the picture until Esc. Double-clicking the name of any clip on the timeline selects it and moves the playhead to where it first appears.

## Comments

Leave notes on the picture for a coding agent to act on.

1. Click the speech bubble beside the ✎, or press `c`. Over the picture the pointer becomes a blue teardrop whose sharp corner is the spot.
2. Click the spot you mean. Origami pauses and pins a comment there at the playhead.
3. Type it. Enter or a click elsewhere keeps it, Esc drops it.

The speech bubble beside the gear shows how many comments are not done yet and lists them all, each with its time. Click one to go to its frame, where its pin and words show on the picture while paused. The circle checks a comment off, or opens it again, and the cross deletes it, which cmd+z does not undo. A checked-off comment leaves the picture: click it in the list to see it there again, until your next click.

An agent that made the change checks the comment off itself: see [Agents](using-an-agent.html#comments).

Comments are kept on your Mac by the script's path, not in the script. Moving or renaming the project leaves them behind.

## Voiceover

Click the red dot in the timeline bar to record your voice from the playhead while the video plays. Space, or a click on the stop square, keeps the take. Esc discards it.

A kept take is saved as `voice/take-1.wav` beside the script, then `take-2.wav` and so on, and added to the script at the time you started. cmd+z removes it from the script.

```js
const voice_1 = sound("voice/take-1.wav")
// and voice_1.at(2.5) inside the script's stack
```

- The microphone button beside ✕ in the timeline bar picks the input.
- A take of pure silence is not added. Allow the microphone for Origami in System Settings, Privacy & Security.
- If the file can no longer be written while you record, for example because the disk is full, the recording stops by itself and the status bar says "recording stopped". What was recorded up to then is kept and added like any other take. When nothing was recorded, nothing is added.

## History

Every save keeps a version of the script on your Mac, so you can see what changed and bring an earlier version back.

1. Open the list with the ↺ button at the right end of the code pane's header, cmd+y, File › History… or `:history`.
2. Click a version, or move with j and k (or the arrow keys) and press Enter, to compare it with the code on screen, saved or not.
3. Click **Restore this version**, or press r. It is saved as a new version on top, and the list stays open.

Restoring loses nothing: the code that was on screen is kept as a version first, even if it was not saved, and cmd+z undoes the restore. While the file has changed on disk, pick keep mine or use disk first.

**The list** is newest first, grouped by day. Each row shows when, what changed, and how many lines were added (green) and removed (red). The newest is marked current unless the code on screen has unsaved changes.

| Row | Means |
|---|---|
| `dome · temperature -4 → -10` | the numbers in one call on a named clip changed |
| a line of code | the first line of any other change |
| `↺ restored 11:31` | a restore |
| `changed on disk` | text another program wrote while you had unsaved changes |

**The comparison** shows lines only in that version in red, and lines that came after it in green with their line number. The rest is dimmed, and long unchanged stretches fold to `⋯ 12 unchanged lines`. `]c` and `[c`, or ↓ and ↑ in the bar, jump between changes. `← back` or Esc returns to the list, and Esc again closes it.

**What is kept.** Every save makes a version: cmd+s, Save when Origami asks about unsaved changes, and every edit that saves by itself. A save that changes nothing keeps nothing. Saves less than a minute apart that change the same lines become one version, so a whole slider drag is one entry. Choosing use disk after the file changed on disk keeps the code on screen as a version first.

| Age | Versions kept |
|---|---|
| Up to 7 days | all |
| Up to 30 days | the last of each hour |
| Up to a year | the last of each day |
| Over a year | none |

Each script keeps at most about 50 MB, dropping the oldest first. History size per project in [Settings](#settings) changes that. Old versions are removed the first time a script is saved after Origami opens.

**Where.** In `~/Library/Application Support/Origami/history`, in a folder named from the script's path, readable only by your account. Versions never go in the project folder, so they do not travel with a shared project, and moving or renaming the project starts a new history. A folder that names another script, such as one copied in by hand, is left alone, and that script keeps no versions. Each version is flushed to disk right after its save, so a power cut loses at most the versions still being written.

**Removing versions.** A version keeps everything that was in the script when it was saved, including text you later delete, such as a pasted password, for up to a year. To remove a script's versions, click clear at the bottom of the list and then remove, or type `:history clear` and answer Remove. This cannot be undone. To remove them by hand, quit Origami and delete the script's folder (the `path` file in each folder names its script), or the whole `history` folder.

## Export

Press cmd+shift+e, or pick File › Export… or ⋯ › export. Enter exports, Esc cancels.

| Choice | Options | Starts as |
|---|---|---|
| Save as | any name and folder | `<folder name>.mp4` beside the script |
| Resolution | the timeline's size, 4K, 1080p, 720p: 2160, 1080 or 720 pixels on the shorter side | Timeline |
| Format | H.264, HEVC, or ProRes 422 saved as `.mov` | H.264 |
| Quality | High, Standard, Small. ProRes has one quality | High |
| Range | the whole timeline or the selected clip | Whole timeline |
| Audio | on or off | on |

The dialog shows an estimate of the file's size. In a short window the choices scroll and the buttons stay in view. Your choices are remembered for the script, except the range, which always opens on the whole timeline. They are kept in `~/Library/Application Support/Origami/export`, not in the project. [Settings](#settings) changes what a new project starts with.

- If the file already exists, Origami asks first. Replace writes over it, Keep Both saves the new export next to it as `name 2.mp4`, and Cancel goes back to the dialog.
- While the script has an error, Origami shows the error and asks whether to export the last version that worked.
- One export runs at a time. Its progress shows in the status bar. To stop it, close the window or quit, and answer Quit.
- A failed or stopped export leaves any file that was already there untouched. The export is written to a hidden file beside the destination and moved into place when it finishes. The hidden file is removed even if Origami is force-quit or crashes.
- A failed export stays in the status bar until Esc: see [Troubleshooting](troubleshooting.html#an-export-fails-or-stops).

4K draws text and shapes at full size, so they stay sharp. Video is scaled up from the clips.

A size that would draw any clip over 16384 pixels on a side, or over 64 million pixels in all when that is more than the whole frame, is refused with the clip's line. Pick a smaller size or make the clip smaller. A `rect`, `line`, `path`, `star`, `image` or `color` in 3D that casts no shadow is not refused: it is drawn at the size it shows, softer where that is over the limit.

### Export without the dialog

`:export name.mp4` exports straight away beside the script, at the timeline's size, as H.264 in Standard quality with sound. With no name it writes `out.mp4`. It asks the same questions about an existing file or a script error.

`:export --dry-run` writes the ffmpeg command to `export.sh` instead, and asks before replacing one. That command, like the one `origami render --dry-run` prints, reads the pictures of plain text and shapes from a folder named `origami-` and two numbers in the Mac's temporary folder (`$TMPDIR`). Origami leaves that folder there so the command works later; delete it once you have run the command. A timeline with no such pictures leaves no folder.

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
| | New text clip length, 0.5 to 60 seconds: new text and dropped pictures | 3 seconds |
| Preview | Default quality: Auto, Full, Half or Quarter | Auto |
| | Use proxy files while scrubbing: a camera's small `.LRF` copy beside the clip | on |
| | Frame cache memory. Auto is an eighth of the Mac's memory, up to 1 GB | Auto |
| | Media cache: clear what Origami has read and drawn | |
| Audio | Output device, Microphone | System default |
| Export | Format, Quality, Resolution and Include audio that the [Export](#export) dialog starts with | H.264, High, Timeline, on |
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
- With reloading off, a script that changes on disk leaves the code as it is and a bar above it asks whether to keep yours or use the file's. Unsaved code is still merged while merging is on; switch both off to be asked every time.
- A different ffmpeg or agent port takes effect the next time Origami opens. The ffmpeg you pick needs `ffprobe` in the same folder, or Origami looks for ffprobe as before.

Settings are kept in `~/Library/Application Support/Origami/settings.json`, a plain file you can also edit by hand while Origami is closed. Reveal in Finder in General shows it. A value Origami cannot read goes back to its default and the rest are kept. If the whole file is not valid JSON, Origami moves it aside as `settings.broken.json` and starts from the defaults.

## Shortcuts

These are the keys Origami starts with. Keys without cmd work while you are not typing in the code: press Esc to leave it.

| Key | What it does | Can be changed |
|---|---|---|
| Space | play, pause | yes |
| ← → | one frame back, forward | yes |
| f | full-screen preview | yes |
| s | split the clip at the playhead | yes |
| delete | delete the clip, or the selected key in the Motion tab | yes |
| t | type tool | yes |
| c | comment tool | yes |
| cmd+d | duplicate the clip | yes |
| cmd+x, cmd+c, cmd+v | cut, copy, paste: text while the caret is in the code, the clip otherwise | |
| cmd+z, cmd+shift+z | undo, redo | |
| cmd+s | save | yes |
| cmd+f | search the code | yes |
| cmd+g, cmd+shift+g | next, previous match | |
| cmd+a | select all the code | |
| cmd+← cmd+→ | start, end of the line. With shift, selects | |
| cmd+↑ cmd+↓ | start, end of the script. With shift, selects | |
| cmd+opt+[, cmd+opt+] | fold, unfold at the caret | yes |
| cmd+=, cmd+- | bigger, smaller code | yes |
| cmd+0 | reset the panes, the code size and the timeline's zoom | yes |
| cmd+n | new project | yes |
| cmd+o | open a script | yes |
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

The left end of the status bar shows the mode. Origami starts in `-- MOUSE --`, where everything above works. With Vim mode on, press Esc with nothing else open, or click the mode, for `-- NORMAL --`: the mouse no longer edits, and the keys below replace the ones without cmd. `i` or another click goes back.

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
| `v` | start a range at the playhead. `v` again or Esc drops it |
| `y` | copy the selected clip as code, such as `intro.trim("0:02.00", "0:05.00")`. With a range, only that part |
| `gd` | open the script at the clip's line in `$EDITOR`, or Zed. It must be an editor with its own window |
| `/` | search clip names. Enter jumps to the next clip whose name holds the text, then `n` and `N` go to the next and previous |
| `za` `zM` `zR` | fold at the clip's line, fold all, unfold all |
| `t` | the [type tool](#type-tool) |
| `c` | a [comment](#comments) |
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
| `:export name.mp4`, `:export --dry-run` | see Export without the dialog, under [Export](#export) |
| `:history`, `:history clear` | see [History](#history) |
| `:ir` | writes the timeline as JSON to `.origami/ir.json` in the project folder |
| `:help` | shows a sheet of keys. Esc closes it |
| `:q` | closes the window, and quits Origami when it is the last one. With unsaved changes it says so, and `:q!` closes without saving |

## Layout

Drag the edge between panes to resize. cmd+0 resets the panes, the code size and the timeline's zoom.

The ⋯ menu in the timeline bar has zoom in, zoom out, full screen, bigger code, smaller code, reset layout, export and the preview quality.

When the left pane is too narrow for the whole timeline bar, the bar leaves out what does not fit, in this order: the timecode (the status bar still shows it), then undo, redo, delete and the microphone, then the speed, T, ✎, comment and + buttons. The tabs, the transport buttons, the record button and ⋯ always stay, and everything comes back when the pane is wide enough.

## Menus

The menu bar shows each item's shortcut beside it.

| Menu | Items |
|---|---|
| Origami | About Origami, Check for Updates…, Settings…, Share Usage and Crash Reports, Hide Origami, Hide Others, Quit Origami |
| File | New, Open…, Open Recent, Save, History…, Export…, Close Window |
| Edit | Undo, Redo, Cut, Copy, Paste, Duplicate, Select All, Find |
| View | Full-screen Preview, Bigger Text, Smaller Text, Actual Size, Fold, Unfold |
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
