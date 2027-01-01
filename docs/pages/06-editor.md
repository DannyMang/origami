# Editor

The Origami window shows the picture at the top left, the timeline under it and your script on the right. A change on the picture or the timeline rewrites the script, and a saved change to the script redraws the picture. To put the script away, click the button left of the gear at the top right: see [Layout](shortcuts-and-settings.html#layout).

1. Press cmd+n, type a name and press Enter. A new project opens with an empty timeline and a black frame where the picture will be. The line in the frame, which says how to begin, is never part of the video.
2. Drag a video from Finder onto the timeline.
3. Press Space to play.
4. Press Export at the top right, or cmd+shift+e, then Enter, to export.

All keys, commands, menus and settings are on [Shortcuts and settings](shortcuts-and-settings.html).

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

- The left and right arrows step one frame, as do |◀ and ▶|. Home and End go to the start and the end, and the up and down arrows to the previous and next cut, where a clip starts or ends.
- `l` plays, and pressed again goes up to 2x. `k` stops. `j` jumps back one second: Origami does not play backwards.
- The speed button beside the red dot steps through 1x, 2x and 0.5x.
- Click the time at the right end of the timeline bar to copy it in seconds, ready to paste into `at` or `trim`.
- To play in a loop, switch on Loop playback in [Settings](shortcuts-and-settings.html#settings) or type `:set loop`. See [Commands](shortcuts-and-settings.html#commands).
- To make the preview sharper or faster, pick auto, full, half or quarter beside preview in the ⋯ menu. This writes `settings({ preview })` in the script; auto removes it.

If a video or sound file is moved or deleted after the script was read, playing from then on stops where the playhead is, and the status bar names the clip's line. Playback already running when a file goes keeps going until the next play, seek or loop.

## Full-screen preview

Press `f`, click the corner icon above the preview, or pick View › Full-screen Preview to fill the window with the picture. Move the mouse to show a bar with play, the time and a line to drag the playhead along. It hides again after two seconds. Space, `j`, `k`, `l`, the arrows, Home and End still work. In `-- NORMAL --` [mode](shortcuts-and-settings.html#keyboard-mode) only Space does. Esc, `f` or the icon in the bar goes back.

## Timeline

The Timeline tab shows every clip as a bar: pictures in the lanes above, sound below. A video with sound has a bar in both. Clips that follow each other share a lane, and a clip stays in its lane while you edit others. Of two videos or images shown at once, the one on top is in the higher lane. The [Motion](motion.html#motion-tab) and [Graph](motion.html#graph-tab) tabs beside it show how clips are animated.

| To | Do this | Written in the script |
|---|---|---|
| Move the playhead | drag the ruler, or double-click empty space | |
| Select a clip | click it | |
| Select several clips | shift+click each one, or drag a box from an empty part of the timeline | |
| Select every clip | cmd+a, while you are not typing in the code or a field | |
| Move a clip | drag it. With several selected, drag any one of them | `.shift(...)` |
| Trim a clip | drag an edge | `.trim(...)` on a video or sound, `.for(...)` on anything else, and `.shift(...)` when the left edge moves a clip in a `stack` |
| Fade a clip in or out | point at it and drag the dot in its bottom corner inwards | `.fade(...)` |
| Change a fade | drag the dot where it ends, at the top of its curve, or where a fade out begins: sideways for the length, up or down to bend it | `.fade(...)` |
| Change a sound's volume | drag the line across its bar up or down, from silent to twice as loud | `.volume(...)` |
| Add text or a caption | + menu | `text("text")` or `caption("caption")` at the playhead, for 3 seconds |
| Draw a rectangle | + menu, or press r, then drag in the picture | `rect(...)` at the playhead, for 3 seconds. See [Rectangle tool](#rectangle-tool) |
| Add files | drag them from Finder | see [Add files](#add-files) |
| Zoom | scroll, or cmd+scroll when there are more lanes than fit | |
| Move along | scroll sideways, up to a fifth of the view past the end | |
| See more lanes | scroll, when there are more than fit | |

- A dragged clip, a dragged edge of a clip, and a file you drop snap to the edges of other clips, the start and the playhead. So music ends exactly with the video when you drag its end there. Hold cmd while you drag to place it freely.
- Esc while you drag puts the clip back. Any other key ends the drag where it is, as one undo step, and then does its work.
- Dragging a fade's dot by a second changes the fade by a second. Dragging it back to the end of its clip takes the fade away. A looped clip fades once over all its repeats, so its corner dots are on the first and the last one. Clips too narrow on screen show no dots: zoom in.
- The line on a sound's bar is its volume, and the waveform is drawn as loud as the clip plays. Full volume is a little above the middle, and the line catches there; hold cmd to pass it freely. The bar of a video's sound changes that video. With several clips selected, the others change by the same ratio. A muted clip has a flat waveform and its line at the bottom: drag it up to hear the clip again. Esc while you drag puts the line back. A grey line is a volume written as a name or a sum, such as `.volume(quiet)`: change it in the code. On low or narrow bars the line only shows the volume: make the timeline taller or zoom in to drag it.
- A clip is never shorter than 0.04 seconds. Trimming a video or sound removes its `.for(...)`, so the clip is exactly as long as you dragged it.
- Every selected clip is outlined. Shift+click a selected clip to take it out, click one clip to select only it, and click an empty part to select none. The box selects each clip it touches. Dragging the ruler still moves the playhead.
- Selecting a clip scrolls the code to it, sideways too when its line is long, and outlines the clip's own code, such as `song.at(3.6)` inside a longer `stack(...)` line. Clicking a line of code moves the playhead to the clip on that line and selects it.
- A thin bar in the clip's colour marks the code of every clip under the playhead, where it is made and where it is used.
- For text, the + menu selects the new word in the code. Type yours over it and press cmd+s. For a caption, type the words [on the picture](#edit-text-on-the-picture).

The ↩, ↪ and ✕ buttons in the timeline bar undo, redo and delete.

## Cut, copy and split clips

Right-click a clip (a two-finger click) for this menu, or use the [keys](shortcuts-and-settings.html#shortcuts) while you are not typing in the code.

| Item | What it does |
|---|---|
| Split at playhead | cuts a clip in two at the playhead: a video or sound by trimming each part, text, a picture, a colour or a shape by giving each part its own `.for`. Each part must be at least 0.04 seconds |
| Cut | copies the clip's code and removes it |
| Copy | copies the clip's code |
| Paste at playhead | adds the clip last copied to the script's `stack`, starting at the playhead. With the playhead on the last frame, where End puts it, the clip starts exactly at the end, so End then cmd+v appends |
| Paste look | gives the selected clips the colour, blur and effects of the clip last copied. See [Paste a look](#paste-a-look) |
| Duplicate | adds a copy right after the clip and selects the copy, so pressing it again adds another after that |
| Dissolve into next | mixes the clip into the one that follows it directly on its track. See [Dissolve two clips](#dissolve-two-clips) |
| Detach sound | makes the sound of a video its own clip. Only a video with sound has this item. See [Detach the sound](#detach-the-sound) |
| Adjust | opens the [Adjust tab](#adjust) for the clip |
| Delete | removes the clip from the script. In a `stack` this leaves a hole |
| Delete and close gap | removes the clip and moves the later clips on its track earlier. See [Close gaps](#close-gaps) |

With several clips selected, Cut, Copy, Duplicate, Delete, Delete and close gap and a drag change all of them in one step, so one cmd+z takes it back. Paste puts the copied clips at the playhead with the same time between them, and Duplicate puts the copies right after the last selected clip, both in the script's `stack`. The pasted or duplicated clips are then the selection. When one of the clips cannot be changed, none is, and the status bar names it. Each piece of code changes once: the repeats of a looped clip move together even when only some are selected, and a matte or the clips inside a merged group go with the clip that holds them. The selection ends when you open the Motion or Graph tab. A `dissolve()` between two clips is not copied with them: pasted and duplicated clips come without it. Right after an edit the timeline takes a moment to read the script again. An edit key pressed in that moment is kept and done as soon as the script has been read, in the order you pressed, so cmd+d three times makes three copies and a held nudge key skips nothing. Up to 16 presses are kept; a click or Escape drops them. Any key pressed while some wait, cmd+z included, takes its turn after them, so quick keys end where slow ones would. When the script has an error nothing is kept and the status bar shows the error. [Dissolve](#dissolve-two-clips) mixes every cut between the selected clips. Trimming, Split, the Motion tab and the outline in the code use one clip: the last one you clicked, or after cmd+a the one that was selected or lies under the playhead.

The keys act on the clip you clicked. It stays selected while you step through frames, play or move the playhead, until you click another one. Esc or a click on an empty part of the timeline lets it go, and Delete then removes no clip until the playhead moves. With Vim mode on, the first Esc goes to `-- NORMAL --` and the next one lets the clip go. Removing the last clip leaves an empty timeline, and the next video you add sets the project's size unless the script has `settings({ size })`. With nothing selected, the keys act on the lowest clip under the playhead, the one that comes first in the script. `s` always cuts at the playhead: the selected clip when the playhead is in it, or else that lowest clip, and the clip you clicked stays selected. To split a clip that lies over others, click it with the playhead in it, then press `s`. When the script is changed in another program, or you type in it and save, the same clip stays selected, wherever its code went. If it is gone, nothing is selected.

A clip copied in one window can be pasted in another. The paste holds the clip's files and values written out, such as `video("/Users/me/trip/surf.mp4").trim(0, 4)`, because names defined in one script are not known in the other. When a value cannot be written out that way, nothing is pasted and the status bar names it.

Each of these rewrites the script and saves it, as do moving and trimming, and cmd+z undoes it. They rewrite only the clip's own call, so a clip that shares its line with others, such as `stack(intro, song.at(3.6))`, works too. Moving and trimming also work on a call that runs over several lines or has a comment after it, and on a clip made once inside a helper call, a list or a matte.

When a change cannot be written safely, the script is left alone and the status bar says why:

- One call makes several clips, such as one in a loop. The message names the line and how many clips it makes. Write the clip out on its own to change it alone.
- The clip sits inside another clip's call, as a matte does. The menu items then say the line holds more than the clip.
- The code has unsaved lines added or removed. Press cmd+s first.
- You press `s`, or trim to the playhead, and unsaved code changes the clip itself, such as another `trim` or text, moves it in time, or adds or removes lines above it. Press cmd+s first. Unsaved code that does not run, such as a half-typed line anywhere in the script, stops it too. Other unsaved changes do not. Dragging the left or right edge of a clip and typing its length in [Adjust](#adjust) wait for the same check.
- A clip that is looped and then cut short, as in `.loop(3).for(2.5)`, cannot be trimmed by dragging.
- A video or sound held with `.for` cannot be split.

### Paste a look

Copy a clip, select one or more others and press opt+cmd+v, or pick Paste look in the menu. Each of them then looks like the copied clip: the same colour methods, `look` and `inputLut` files, `blur` and other effects such as `lens`, `noise` or `roughen`. What they had of these before is replaced. Position, scale, opacity, length, speed, fades and sound stay as they are.

- With several clips copied, the look is that of the last one you clicked.
- An effect with keyframes keeps its keys, and their times count from the start of the clip it is pasted on.
- When a colour or effect of a clip is set somewhere else in the script, such as on the group around it, and the look cannot be reached without changing other clips, nothing changes and the status bar says why.

### Detach the sound

Detach sound in the menu of a video writes its sound as a clip of its own, under the video's name with `_sound` after it: `falls.trim(0, 6)` becomes `falls.trim(0, 6).mute()` and `falls_sound.trim(0, 6)`.

It has the same trim, speed, volume, fades and place, so the video sounds as before until you move or trim one of the two. The video is muted, and its empty sound bar is hidden while the sound plays any of the same footage. Drag the left end of the sound to let it start before the picture. One cmd+z joins the two again. Where the video dissolves into another clip, the sound gets a fade over the same time, a little different in shape from that of the dissolve.

## Dissolve two clips

Select a clip and press cmd+t, or pick Dissolve into next in its right-click menu or in the Edit menu. The clip then mixes into the one that starts where it ends, over one second, or less when one of the two is too short for that. Their sound mixes too. Every clip keeps its place and the video its length.

- In a `cat`, a `dissolve(1)` is written between the two.
- In a `stack`, the two clips are put into a `cat` of their own with the dissolve between them, because a dissolve only works in a `cat`. The `cat` takes the start of the first clip. Pressing cmd+t on the second clip adds the next one to the same `cat`.
- With several clips selected, every cut between two of them is dissolved in one step, so one cmd+z takes them all back. cmd+a then cmd+t does the whole timeline. A cut that cannot be dissolved is skipped, and the status bar says how many: `2 dissolves added, 1 cut skipped`. Nothing is selected afterwards.
- To change the length, edit the number in the script. To take the dissolve away, press cmd+z or delete its line.
- With one clip selected, nothing changes, and the status bar says why, when no clip follows directly, when the two already dissolve, when the clip is only a sound, or when another clip would move or end up in front of a different one.

## Tracks

The script has no track numbers. Origami lays the clips out from the script: going through the `stack` in order, each clip takes the lowest track that is free at its time, a video or picture always sits above everything it covers, and a title or shape above the videos and pictures it covers. So what the script says about tracks is the order in its `stack`: later is on top, in the picture and in the timeline.

Drag a video, picture, title or shape up or down to change its track. While you drag, it shows on the track it will land on, and it still snaps in time.

- Dropped above a clip it overlaps, it lands on the track above that clip, and the script moves its item after that clip's in the `stack`. Dropped under one, the item moves before it. Nothing else in the script changes, and one cmd+z takes it back.
- Dropped on a free stretch of a lower track, it lands there. A clip that stayed on an upper track after the clips under it went away comes down this way.
- A place that is taken is never overwritten. The clip lands on the nearest track where it can rest: on top of a clip there, or on the lowest free track.
- A track with nothing under it at that time cannot be written as an order, so a clip dropped there comes down to the lowest free track. Among themselves, titles and shapes take the lowest free track, and so do sounds: for them such a drag only brings a clip left on an upper track back down.
- The sounds of the videos follow their videos: the sound of the upper video is on the lower sound track. Music and voice-overs stay on their tracks, and a track left empty closes up.
- The clips it overlaps settle with it: each comes down as far as it can, which is where it would be when the project is opened again. Clips elsewhere keep their tracks.
- With several clips selected, a drag moves them in time and each stays on its track.
- The new order is written a moment after the drop. Whatever you click or drag in that moment is kept, and the drop is its own undo step before it. A second drag to another track in that moment keeps its track, and so does the clip when the `stack` is changed from outside Origami in that moment; the status bar says so. Escape in that moment takes back the whole drag, the move in time too.

When a clip cannot go to the track you drag it to, it keeps its own and the status bar says why. The same happens when the order cannot be written safely: the clip is inside a `cat`, shares a `dissolve` with the clip beside it, comes from a loop or a list together with other clips, would cross a `dissolve`, or is not in a `stack` at all.

## Trim to the playhead

Trim start to playhead removes a clip from its start to the playhead, and Trim end to playhead removes it from the playhead to its end. Neither has a key until you choose one, under Timeline in [Settings › Keyboard](shortcuts-and-settings.html#settings). The later clips on the same track move up to close the gap, as [Delete and close gap](#close-gaps) does. The clip is the selected one when the playhead is in it, or else the lowest clip under the playhead, as for `s`.

- The playhead ends at the cut: on the new start of the clip, or where the clip now ends.
- With the playhead on the first frame of the clip or at its end, nothing happens. On the last frame of the project, where playback stops, it counts as being at the end.
- A video or sound gets a new `trim`, anything else a new `for`. Fades, dissolves and keyframes stay on the clip and count from its new start or end, as after dragging an edge.
- One repeat of a looped clip is trimmed alone: `v.trim(0, 1).loop(3)` becomes a `cat` of the repeats before it, the trimmed one and the repeats after it. After `loop`, the clip may have `at`, `shift`, `volume`, `mute`, and `scale`, `pos`, `opacity` or colour settings written as plain numbers; anything else there is left alone.
- A clip that starts before the video does, like `.at(-2)`, starts at 0 after its start is trimmed, with the frame that was under the playhead.
- It is one undo step. What is left must be at least 0.04 seconds and longer than the dissolves on the clip. When the clip or one after it cannot be changed, such as one made in a `map`, nothing changes and the status bar says why.

## Close gaps

Shift+Delete, Edit › Delete and Close Gap, or the same item in the clip's right-click menu removes a clip and moves the later clips on the same track earlier by its length. Plain Delete leaves the hole. With several clips selected, each hole closes on its own track.

To close a hole that is already there, click the empty stretch between two clips on a track. It gets a thin outline, and Delete closes it. Escape or a click elsewhere lets it go. The space after the last clip is not a gap, and neither is the space before the first one.

- Only that track moves. Music, titles and clips on other tracks stay where they are. A video's own sound moves with it.
- In the script, a plain `.at(8)` becomes `.at(6)`. A start written another way, such as `.at(intro + 1)`, keeps its text and gets a `.shift(-2)`. Clips in a `cat` need no change, because a `cat` leaves no hole.
- Two clips with a `dissolve` between them count as one track, though the timeline draws them on two. The dissolves beside a removed clip go with it.
- A `cat` or `stack` whose clips all come later moves once, as a whole, with everything in it.
- It is one undo step. If one clip cannot be moved, such as one made in a loop, or the sound of a video when you close a gap between sounds, nothing changes and the status bar names it.

## Add files

Drag video, sound, picture or `.srt` files from Finder onto the timeline and let go where they should start.

- A blue line shows the time. A dashed outline of each file, as long as the file, sits in the lane it will land in: the first lane of its kind with room for it, or a new lane lit blue. The line turns red when none of the files can go on the timeline.
- Each file becomes a line such as `const drums = sound("drums.mp3")` below the script's other files and `drums.at(4.2)` in its `stack`. It is named after the file, without clashing with a name the script already uses.
- Files dropped on the picture start at the playhead, or after everything when the playhead rests at the end. On an empty timeline a file starts at 0, wherever you let go.
- Several files dropped together line up one after another from where you let go, in the order Finder gives them. Sounds line up in a run of their own, so a song starts with the first video. Every `.srt` starts where you let go.
- Dropped files are read before they are added, which can take a moment. The status bar says so, you can go on working, and cmd+z before they appear calls the drop off.
- A file that cannot be read, such as an empty or half-copied one, is not added, and the status bar names it with the reason. The others are added.
- A picture stays for the New text clip length from [Settings](shortcuts-and-settings.html#settings), 3 seconds to start with.
- Files in the script's folder are written relative to it, others by their full path. When the project already has a copy of a file you drop, the script uses that copy, so Assets lists it once. A copy has the same name, size, modified date and contents: of a file over 2 MB, the first and last MB are compared.
- cmd+z removes the whole drop.

## Assets

The Assets tab beside the script lists the project's media: every video, sound, picture and `.srt` file in the project's folder and its subfolders, and any the script uses from elsewhere on this Mac, which show their folder instead of a date. Click the script's name, or press Esc, to go back to the code.

- **Use one.** Drag it onto the timeline and let go where it should start, as with a file from Finder.
- **Without a mouse.** Tab goes to the list, and opens it if the script is showing. The up and down arrows pick a file, and in Gallery left and right do too. Enter puts it on the timeline at the playhead and moves the playhead to its end, so pressing Enter for one file after another lines them up. Tab or Esc gives the arrows back to the playhead. Clicking a file picks it too, and a click anywhere else lets go of the list.
- **Preview.** Rest the pointer on a row for a card with the picture, which plays, and the file's length, picture size and file size. Double-click to keep the card open as a player, and again, or Esc, to close it.
- **Add only a part.** In the player of a video or sound, press i where the part should start and o where it should end, or drag the two ends of the bar. The frame you see when you press o is the last one of the part. The player shows both times and the length of the part. Enter or **Add this part** puts the part on the timeline at the playhead, and dragging the picture, or the waveform of a sound, puts it where you let go. The script gets the file with a `trim`. Without marks the whole file is added. An i after the end, or an o before the start, takes the other mark away.
- **Keys in the player.** While it is open, space plays the file, ← and → step one frame of the project, and ↑ and ↓ go to the previous and next mark or end of the file. Close it to give these keys back to the timeline and the list.
- **Views.** Right-click for Compact, with one line for each file, Detailed, with a picture, or Gallery, with only the videos and pictures. In Gallery the video under the pointer plays without sound.
- **Drop files in.** Drag files from Finder onto the list and let go anywhere in the dashed box. If the script is showing, hold them over the Assets tab and it opens.
- **Import…**, cmd+i or File › Import… picks files in a dialog instead, and Assets then opens if it was closed. Either way they are copied into the project's folder and the originals stay where they are. Importing a file the project already has does nothing. A different file whose name is already taken in the folder is not imported, and neither is a folder.
- **Progress.** A file being copied is in the list at once, with a bar and how much of it is copied. It can be used when the bar is gone. More files can be added meanwhile, and wait their turn.
- **Show in Finder** is in the right-click menu of a file. To remove a file from the project, move it to the Trash there.

Hidden files and `node_modules` are left out, folders are read 5 deep, and a script kept directly in your home folder lists only the files beside it.

## Adjust

The Adjust tab beside Assets changes the outlined clip: the one you clicked, or else the one under the playhead. Right-click a clip and choose Adjust to open it, also when the code panel is hidden. It shows only what fits the clip: a sound has no colour, and a title has no sound or speed.

| Control | What it writes in the script |
|---|---|
| Font | `font` of a text or caption. The list shows each name in its own font and has a search field: type a part of the name, then press Enter or click one. "default" takes the font out of the script |
| Size | `size` of a text or caption. A typed size may go up to 1000 |
| Text colour, Background | `color` and `background` of a text or caption. Click the square to pick a colour. A background says "none" until one is picked, and the crossed-out square in the picker takes it out again |
| Outline, Outline width | `outline` and `outlineWidth` of a text or caption. An outline says "none" until a colour is picked, and the crossed-out square in the picker takes it out again. The width shows once there is an outline |
| Fill | `color` of a rectangle or a drawn shape. For an open line it is the colour of the line |
| Width, Height | the first two numbers of `rect`, up to the size of the project |
| Corners | `radius` of a rectangle, up to half its shorter side |
| Position x, Position y | `pos`, the top left corner as a share of the frame: 0 is the left or top edge, 1 the right or bottom edge |
| Scale | `scale`, from 0 to 4 |
| Rotation | `rotate`, from -180° to 180° |
| Opacity | `opacity`, from 0 to 100 % |
| In the frame: Fit, Fill | Fill makes a video or image cover the frame, with `scale`. Shown when its shape is not the project's |
| Volume | `volume`, from 0 to 200 %. The line on the clip in the timeline sets the same value, and changing either one turns a muted clip on again |
| Mute | `mute`. The clip keeps its place on the timeline, and the project and its exported video keep their length |
| Speed | `speed`, from 0.25x to 4x with 1x in the middle |
| Backwards | `reverse` |
| Exposure, Contrast, Saturation, Temperature, Tint | the [colour](color.html) method of that name |

- Click a number to type one, then press Enter. A typed volume, speed, position, scale, rotation, width, height or corner may go past the ends of the slider, but a speed has to be above 0. What is not a plain number, such as `-12 dB`, is not taken. Double-click a slider to put it back to its default, which takes the method out of the script. Width and height have no default, so a double-click leaves them as they are.
- The two fields below the colours take a code, such as `#ff8800`, and an opacity in percent. The code has 3, 6 or 8 digits, with or without `#`, and the last two of 8 are the opacity. Enter applies, Esc keeps the old value.
- One drag is one undo step, and Esc while you drag puts the value back.
- The length at the top is the clip's own, from cut to cut. Click it, type the seconds, such as `5` or `4 s`, and press Enter. The start stays, and the rest goes as when you drag the clip's right edge: later clips move only in a `cat`, and a video or sound stops at the end of its file, which the status bar says. A length has to be above 0. Beside a [dissolve](#dissolve-two-clips) the timeline draws the clip longer, as it plays on for half the dissolve.
- Making a clip faster or slower moves no other clip in a `stack`, so a faster clip leaves a hole after it. See [Close gaps](#close-gaps).
- Hold to see before shows the picture without the clip's colour changes for as long as you press it. Reset colour takes away the five colour values above and the colour controls you [added](#choose-the-controls), and leaves curves, looks and other colour methods. Neither one touches Blur, which is an effect.
- Font, Size, the colours and the shape of a rectangle are kept once, where the text, rectangle or drawn shape is made. One the script uses several times, those of a loop and the captions of one `.srt` file therefore change together.
- With several clips selected, a change goes to all of them in one undo step. If one cannot take it, none changes. A dash means the clips have different values.
- A position, scale, rotation or opacity with [keyframes](motion.html#keys) shows a diamond and how many keys it has. Adjust leaves it as it is, and Show in Motion opens the clip in the Motion tab.
- A control is grey when its value is not a plain number in the script, such as `.volume(level)`, or when it is set on a group around the clip. Click it and the status bar says why.

The switch at the top goes between Clip and Project. The tab opens on Clip when a clip is outlined, and on Project when none is. Project stays there while you move the playhead, until you pick a clip. A click on an empty part of the timeline goes to Project too. For a phone video, pick 9:16 there. That side sets the shape (16:9, 9:16, 1:1 or 4:5), the size (720p, 1080p or 4K) and the frames per second (24, 25, 30 or 60), all written in `settings(...)`. When the project has another size or speed, that is shown too. In an empty project, a size chosen here stays when you add the first video.

### Choose the controls

"+ Add control" below the controls of a clip opens a list you can search. Up and down move, Enter or a click adds, Esc closes. An added control goes under "Added by you".

| Control | What it writes in the script |
|---|---|
| Blur | [`blur`](methods.html#blur), from 0 to 30 pixels. A typed number may go up to 16384 |
| Vibrance, Highlights, Shadows, Whites, Blacks, Faded film | the [colour](color.html) method of that name |

Right-click a control to hide it, which puts it in the list, or to restore the first set. Hiding a control never changes the script, and a clip whose script already uses a hidden control still shows it. The choice is kept on this Mac and used in every project.

## Code

Click in the code to type. A click in the empty space below it puts the caret at the end. The picture does not change until you save with cmd+s. Esc leaves the code, so that keys such as Space and `s` work on the video again.

Tab adds 2 spaces, or the tab width from [Settings](shortcuts-and-settings.html#settings). Double-click selects a word and triple-click a line. Shift+click selects from the caret to the click.

## Autocomplete

A list of matching names opens under the caret as you type. It lists only what Origami has. Up and down move, Enter or Tab accepts, Esc closes.

| Where you type | What it lists |
|---|---|
| After a dot on a clip | the methods that kind of clip accepts: `trim`, `speed`, `temperature`, ... |
| At the start of a word | clip functions (`video`, `sound`, `text`, `cat`, `stack`, ...) and the variables defined in the file |
| `video("`, `sound("`, `image("`, `model("`, `captions("` | files in that folder, without scripts |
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

Triple-click a line that loads or uses a video or sound to open a small player for it: a play button and a bar to drag. Esc, typing or a click elsewhere closes it.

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
clip.tirm(0, 1)          // tirm is not a clip method: did you mean trim or tint?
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

Click a gutter arrow to hide a block or a run of definitions. cmd+opt+[ folds at the caret, cmd+opt+] unfolds. When a script opens, runs of 8 or more definitions or comment lines start folded; Fold long blocks on open in [Settings](shortcuts-and-settings.html#settings) turns that off.

## Saving

cmd+s saves the code you type. Everything done with the mouse saves by itself: sliders, timeline drags, the tools and the Motion tab. That writes the whole script, including code you typed and had not saved.

- When a save cannot be written, such as onto a full disk or a read-only file, the status bar says why and the code stays on screen as unsaved.
- Opening another script in the window, closing it or quitting with unsaved changes asks first: Save, Discard or Cancel. Quitting asks in each window that has unsaved changes. Save also writes a length still in its box in [Adjust](#adjust), if it is a number above 0. If code that does not run or an edit just before it stops that, the window stays open and the status bar says why.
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

With reloading or merging switched off in [Settings](shortcuts-and-settings.html#settings), under Files, Origami does not merge: your code stays as it is and the bar asks, keep mine or use disk.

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
- `trim` slides up to the length of the file and `fade` times up to the length of the clip, so they need a clip that is on the timeline.
- A time written as `"0:10"` becomes seconds once you drag it.
- These get no control: a variable, a sum, keys, or a value that follows another clip.
- `loop`, `for`, `at` and `shift` have no range to slide over. Type the number, or drag the clip on the [timeline](#timeline).

You cannot yet pick a colour from the preview, or scrub frames to set a time.

## Type tool

Click the T beside the speed button, or press `t`, then click anywhere in the picture and type. Or type at once, without a click: the first letter starts the text in the middle of the picture. Enter, Esc or a click elsewhere saves the words. Esc before you type removes the new text.

While the tool waits, every letter, digit and sign starts a text, so a second `t` does too. Esc or a click on the T puts the tool away. Space still plays, and the arrows and cmd keys do what they always do.

Origami adds `text("text").at(<playhead>).for(3).pos(x, y)` to your script, with the top-left corner at the spot you clicked. A text started by typing gets `.pos(0.5, 0.5).centered()`, so it stays in the middle as it grows. On the last frame, where the playhead rests after playing, the text ends with the video instead. The text is as large as 72 pixels in a 1080p picture: in a smaller or larger project its `size` is written to match. It is white, or black on a part of the picture that is nearly white. The 3 seconds is the New text clip length in [Settings](shortcuts-and-settings.html#settings). To change the text later, click its call for the size slider and colour, or drag it in the preview.

## Edit text on the picture

After + › caption the new caption is open on the picture with its words selected, so you can type at once. Double-click any text or caption in the preview to change its words. All of them are selected, so typing replaces them; press an arrow key first to add to them. Enter, Esc or a click elsewhere saves them into the script, and shift+Enter starts a new line. cmd+z takes the change back. If another program changes the script while you type, the words follow their line. If it changes that same line, both versions stay above the code for you to choose from.

This works when the words are a quoted string in the `text("...")` call. For words that come from a variable, a template or a captions file, or a call that makes several texts, edit the script instead.

## Fonts

Click a `text(` or `caption(` call in the code, or open the clip in the [Motion tab](motion.html#motion-tab), and click the font row. It lists the font files beside your script or in `fonts/`, and every font installed on this Mac.

Type to narrow the list, click a font or press Enter for the first match, Esc to close. Picking writes `font: "Name"` into that call's options, adding the options if there are none and replacing a variable in that call only. "default" removes it.

## Rectangle tool

Press r, or pick rectangle in the + menu, then drag in the picture from one corner to the other. Esc, or r again, cancels.

Origami adds a [rect](video.html#rect) at the playhead and selects it, as one undo step:

```js
rect(960, 270).at(1.5).for(3).pos(0.25, 0.5)
```

A drag past the edge of the picture stops at the edge. The rectangle is white, or black where the picture is nearly white.

## Pen tool

Click the ✎ beside the T, then click points around a shape in the picture. Click the first point again, after at least three, to close it. Esc, or the ✎ again, cancels.

To draw a line instead of a shape, press Enter or double-click after at least two points. The path is then written with `width: 4`, which leaves it open and draws the line through the points.

Origami writes the shape above the script's last statement as a [path](video.html#path) named `shape`, then `shape2` and so on, and puts it on the timeline at the playhead, as one undo step:

```js
const shape = path([
  [0.25, 0.25], [0.75, 0.25], [0.5, 0.75],
])

stack(
  video("beach.mp4"),
  shape.at(1.5).for(3),
)
```

The points of a shape are straight corners. To round the shape through them, add `curve: true` to its options at the end: `], { curve: true })`, or `], { color: "#000000", curve: true })` for one with a colour. A line always curves through its points.

To use the shape as a [matte](arranging.html#matte), delete it from the timeline, which keeps `const shape`, and write `clip.matte(shape)`.

Double-click the shape's name in the script to outline it on the picture until Esc. Double-clicking the name of any clip on the timeline selects it and moves the playhead to where it first appears.

## Comments

Leave notes on the picture for a coding agent to act on.

1. Click the speech bubble beside the ✎, or press `c`. Over the picture the pointer becomes a blue teardrop whose sharp corner is the spot.
2. Click the spot you mean. Origami pauses and pins a comment there at the playhead.
3. Type it. Enter or a click elsewhere keeps it, Esc drops it.

The speech bubble beside the gear shows how many comments are not done yet and lists them all, each with its time. Click one to go to its frame, where its pin and words show on the picture while paused. The circle verifies a comment, or opens it again, and the cross deletes it, which cmd+z does not undo. A verified comment leaves the picture: click it in the list to see it there again, until your next click.

An agent that made the change answers the comment with a few words, shown beside it. It cannot verify it: see [Agents](using-an-agent.html#comments).

**Comments follow their clip.** A comment belongs to the clip under its spot, not to a time. When you or an agent move, trim or retime that clip, or add lines above it, the comment moves to where that moment of the clip plays now. When the clip is deleted the comment stays in the list, marked unplaced, at its last time.

**Review rounds.** Each export starts a round. Origami keeps the script as it was, as a version named like `round 2 · trip.mp4` in [History](#history), and writes `trip.mp4.origami.json` beside the video. That file holds a hash of the script, the round, and the frame rate, length and size of the export; importing notes reads it, and the video plays without it.

At the next export, every open comment whose clip's lines changed since the last round turns to a half-filled circle: changed, waiting for you to look. Click the circle to verify it, or ↺ to open it again. The round's row in History lists its comments with their state and the lines that changed.

**Notes from a review tool.** File › Import Notes… reads comments made on one of your exports: a Frame.io comment CSV, any CSV with a time or timecode column and a comment column, a DaVinci Resolve marker EDL, or FCPXML markers. Each lands on the shot playing at its time in that export and follows it into the script as it is now. Timecodes that start at 01:00:00:00 are read from zero.

In a terminal, `origami notes import review.csv edit.js` does the same, and `origami notes export edit.js --format csv` (or `edl`, `fcpxml`) writes your comments for another tool.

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
| `changed on disk` | text another program wrote, kept before a save of yours replaced it |

**The comparison** shows lines only in that version in red, and lines that came after it in green with their line number. The rest is dimmed, and long unchanged stretches fold to `⋯ 12 unchanged lines`. `]c` and `[c`, or ↓ and ↑ in the bar, jump between changes. `← back` or Esc returns to the list, and Esc again closes it.

**What is kept.** Every save makes a version: cmd+s, Save when Origami asks about unsaved changes, and every edit that saves by itself. A save that changes nothing keeps nothing. Saves less than a minute apart that change the same lines become one version, so a whole slider drag is one entry. The first version always stays, and so does a version when the next save has less written in it, not counting spaces or the digits of a number. The first save of a script also keeps the text as Origami opened it, even if another program rewrote it since, so a script written elsewhere, or in a folder that was moved, can be brought back. Choosing use disk after the file changed on disk keeps the code on screen as a version first.

| Age | Versions kept |
|---|---|
| Up to 7 days | all |
| Up to 30 days | the last of each hour |
| Up to a year | the last of each day |
| Over a year | none |

Each script keeps at most about 50 MB, dropping the oldest first. History size per project in [Settings](shortcuts-and-settings.html#settings) changes that. Old versions are removed the first time a script is saved after Origami opens.

**Where.** In `~/Library/Application Support/Origami/history`, in a folder named from the script's path, readable only by your account. Versions never go in the project folder, so they do not travel with a shared project, and moving or renaming the project starts a new history. A folder that names another script, such as one copied in by hand, is left alone, and that script keeps no versions. Each version is flushed to disk right after its save, so a power cut loses at most the versions still being written.

**Removing versions.** A version keeps everything that was in the script when it was saved, including text you later delete, such as a pasted password, for up to a year. To remove a script's versions, click clear at the bottom of the list and then remove, or type `:history clear` and answer Remove. This cannot be undone. To remove them by hand, quit Origami and delete the script's folder (the `path` file in each folder names its script), or the whole `history` folder.

## Export

Press **Export** at the top right of the window or cmd+shift+e, or pick File › Export… or ⋯ › export. Enter exports, Esc cancels.

| Choice | Options | Starts as |
|---|---|---|
| Save as | any name and folder | `<folder name>.mp4` beside the script |
| Resolution | the timeline's size, 4K, 1080p, 720p: 2160, 1080 or 720 pixels on the shorter side | Timeline |
| Format | H.264, HEVC, ProRes 422 saved as `.mov`, or Sound: [only the sound](#export-only-the-sound) | H.264 |
| Quality | High, Standard, Small. ProRes has one quality | High |
| Range | the whole timeline or the selected clip: the one you clicked, or else the one under the playhead | Whole timeline |
| Audio | on or off | on |

The dialog shows the most space the file is likely to take. Quality is what stays the same, so footage with little movement or detail makes a much smaller file. In a short window the choices scroll and the buttons stay in view. Your choices are remembered for the script, except the range, which always opens on the whole timeline. They are kept in `~/Library/Application Support/Origami/export`, not in the project. [Settings](shortcuts-and-settings.html#settings) changes what a new project starts with.

- An empty timeline has nothing to export, and the status bar says so.
- If the file already exists, Origami asks first. Replace writes over it, Keep Both saves the new export next to it as `name 2.mp4`, and Cancel goes back to the dialog.
- While the script has an error, Origami shows the error and asks whether to export the last version that worked.
- One export runs at a time. Its progress shows in the status bar. To stop it, close the window or quit, and answer Quit. A file the export was going to replace is left as it was.
- A failed or stopped export leaves any file that was already there untouched. The export is written to a hidden file beside the destination and moved into place when it finishes. The hidden file is removed even if Origami is force-quit or crashes.
- When an export is done, a box at the bottom right says "Export finished" with the name of the file. Show in Finder shows where it is, Open plays it in your video player, and ✕ closes the box. You can go on editing while it is there, and the next export closes it too.
- A failed export stays in the status bar until Esc: see [Troubleshooting](troubleshooting.html#an-export-fails-or-stops).

4K draws text and shapes at full size, so they stay sharp. Video is scaled up from the clips.

A size that would draw any clip over 16384 pixels on a side, or over 64 million pixels in all when that is more than the whole frame, is refused with the clip's line. Pick a smaller size or make the clip smaller. A `rect`, `line`, `path`, `star`, `image` or `color` in 3D that casts no shadow is not refused: it is drawn at the size it shows, softer where that is over the limit.

### Export only the sound

Pick Sound under Format. File type then takes the place of Resolution and Quality:

| File type | What it makes |
|---|---|
| M4A | AAC at 256 kb/s, the same sound as in an exported video. Sound starts with this |
| WAV | uncompressed 16-bit sound at 48 kHz, about 11.5 MB a minute |
| MP3 | 256 kb/s. Shown only when ffmpeg can make it. The ffmpeg inside the app cannot: pick another one in [Settings](shortcuts-and-settings.html#settings) |

The sound is the mix a video export has, and as long as the timeline, silence at the end included. No picture is drawn, so it takes much less time. Picking a video format again brings back its resolution, quality and audio.

A timeline where every sound is muted, or with none, has no sound to export. The status bar says so and the dialog stays open.

### Export without the dialog

`:export name.mp4` exports straight away beside the script, at the timeline's size, as H.264 in Standard quality with sound. With no name it writes `out.mp4`. A name ending in `.m4a`, `.wav` or `.mp3` exports only the sound. It asks the same questions about an existing file or a script error.

`:export --dry-run` writes the ffmpeg command to `export.sh` instead, and asks before replacing one. That command, like the one `origami render --dry-run` prints, reads the pictures of plain text and shapes from a folder named `origami-` and two numbers in the Mac's temporary folder (`$TMPDIR`). Origami leaves that folder there so the command works later; delete it once you have run the command. A timeline with no such pictures leaves no folder.
