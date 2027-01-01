# Changelog

What changed in each version of Origami. The launch screen shows the version you are running under the name, and clicking it opens that version's release on GitHub; when a newer one is out, that line turns blue and underlined, and clicking it downloads the new version.

## Next (not yet released)

### Dec 31

- The sound can be exported without the picture: pick Sound under Format in the Export dialog, then M4A, WAV or, with an ffmpeg that can make it, MP3. `origami render` and `:export` do the same for a name ending in `.m4a`, `.wav` or `.mp3`. Before, every export was a video. See [Export only the sound](editor.html#export-only-the-sound).
- After + › caption the words are typed on the picture, where they show as you type. Before, they were typed in the code. See [Edit text on the picture](editor.html#edit-text-on-the-picture).
- After `t` you can type at once: the first letter starts a text in the middle of the picture at the playhead. Before, the letters were shortcuts until you clicked the picture, so an `s` split the clip. See [Type tool](editor.html#type-tool).
- The length at the top of Adjust can be typed: click it, type the seconds and press Enter. See [Adjust](editor.html#adjust).

### Dec 30

- A font file made to use up memory or time when it is drawn is replaced by the plain font. Before Origami draws with a font from outside the system folder, a separate process loads it, and is stopped at 512 MB or after 20 seconds.
- The clip you click stays selected while you step through frames, play or move the playhead, so Delete, Adjust and the other clip commands keep working on it. Esc or a click on an empty part of the timeline lets it go. Before, moving the playhead away from it dropped the selection, and Delete could remove the next clip. `s` still cuts at the playhead, also when that is in another clip. See [Cut, copy and split clips](editor.html#cut-copy-and-split-clips).
- cmd+a selects every clip while you are not typing in the code or a field, and cmd+t dissolves every cut between the selected clips in one step. A cut that cannot be dissolved is skipped, and the status bar says how many. See [Dissolve two clips](editor.html#dissolve-two-clips).
- The player of a video or sound in Assets can mark a part of the file: press i and o, or drag the ends of the bar, and Enter, Add this part or dragging the picture puts only that part on the timeline. While the player is open, space, the arrows and Enter act on it. Before, they acted on the timeline, and a file could only be added whole. See [Assets](editor.html#assets).
- An Export button at the top right of the window opens the Export dialog, as cmd+shift+e does. A long project name is cut short in a narrow window, so the buttons beside it stay in view.
- Detach sound in the menu of a video makes its sound a clip of its own, with the same trim, speed, volume and place. The video goes quiet, and the sound can be moved or start earlier. See [Detach the sound](editor.html#detach-the-sound).
- Paste look, in the clip menu or with opt+cmd+v, gives the selected clips the colour, blur and effects of the copied one. Before, opt+cmd+v pasted the clip like cmd+v. See [Paste a look](editor.html#paste-a-look).
- Text and captions can have an outline: `outline` takes a colour and `outlineWidth` a width in pixels. Adjust sets both, as Outline and Outline width. See [text](video.html#text).
- A comment inside the options of a clip, such as `size: 40, // big`, no longer gets in the way of the Motion tab. Before, a value changed there could be written into the comment, where it did nothing, or written a second time.
- Rectangles can be drawn in the picture: press r, or pick rectangle in the + menu, and drag from one corner to the other. See [Rectangle tool](editor.html#rectangle-tool). The + menu also shows the keys for text and rectangle.
- A shape drawn with the ✎ keeps the points you click as straight corners. Before, it was rounded through them. Shapes already in a project look as they did, and `curve: true` still rounds one. See [Pen tool](editor.html#pen-tool).
- What the type tool and the ✎ add is the clip that ends up selected, also when the code has unsaved typing or was changed in another editor at that moment. Before, another clip could be selected, and Delete then removed that one.
- Text, shapes and other clips can be added to a script that only holds `settings(...)`. Before, they were written around the settings, and the script no longer ran.
- Adjust sets the fill, width, height and corners of a rectangle, and the fill of a shape drawn with the ✎. See [Adjust](editor.html#adjust).
- Adjust sets the position, scale, rotation and opacity of a clip with a picture. A value with keyframes shows how many keys it has and a button that opens the clip in Motion, and is never written over. Before, these were only in the Motion tab and the code. See [Adjust](editor.html#adjust).
- Adjust sets the font, size, text colour and background of a text or caption, at the top of the tab. The font list shows each name in its own font and can be searched. A colour can be picked or typed as a code with an opacity, and a background taken out again. Before, these were only in the Motion tab and the code. See [Adjust](editor.html#adjust).
- Stepping through a video with the arrow keys no longer fills the memory. Before, every new frame shown that way stayed in graphics memory until Origami quit.
- A saved script with a bracket left open is marked at that bracket, and the message names its line: `line 3: this ( is never closed`. Before, the mark jumped to the last line on save and the message said `abrupt end`. The indents of the lines tell which bracket it is, so a `)` missing inside a `stack(` is no longer blamed on the `stack(`.
- Shift+click in the code selects from the caret to the click. Before, it only moved the caret, and Backspace then removed a letter there.
- The code scrolls back to the start of its lines when a long line is replaced, deleted or undone, and when Esc leaves the code. Before, it stayed scrolled sideways and hid the first letters.
- The small player that a triple click in the code opens closes when you type or click elsewhere. Before, only Esc and a click in the code closed it.
- Brackets inside a regex, a comment or a backtick string no longer mark a script that is right, or the wrong line of one that is not.
- A value typed in Motion may end in the unit that fits it: `45°` or `45deg` for the rotations, `40px` for sizes, `2x` for scale. Other units are refused, and the status bar says so.
- Numbers a script takes are no longer marked as mistakes for being past the end of a slider, such as the `scale(3.17)` that Fill writes, `speed(8)`, `volume(3)` or `rotate(720)`.
- "Selected clip" in the Export dialog can be picked for the clip outlined under the playhead, without clicking it first.
- A click on a note in the code says that the note was copied, and which. Before, the status bar only said "copied".
- Dragging one of several copies of a clip in the picture moves that copy, also one just pasted or duplicated. Before, all copies moved, or another one did.
- The selected clip stays selected when the script is reordered in another program or in the code. Before, the selection stayed at the same place in the list, and Delete could remove a different clip. When it is not clear which of two clips that look alike it was, nothing stays selected.
- In the Motion tab a clip the script uses several times shows and changes the copy you opened, its keys and eases too. Before, every copy changed. What the script holds once for all copies, such as the size of a text, scale keys where the clip is made or the clips of a loop, still changes for all. See [Motion tab](motion.html#motion-tab).
- A camera or light without a position shows 0.5 in the Motion tab, where it is, and a click on its key diamond leaves it there. Before, it showed 0, and the click moved the camera.
- After Tab in a number field the next digits are no longer shortcuts. Before, a second Tab went to Assets and Enter added a file.
- A click on the selected clip in the Motion tab keeps it selected. Before, it let the clip go.
- The selected clip stays selected when undo or redo brings back, removes or moves another clip, or nothing stays selected when it is not clear which clip it was. Before, the selection stayed at the same place in the list, and Delete could then remove a different clip.
- The list that opens from a row's connection dot says what the dot is for when no clip can be followed, and where to add a key.
- Adjust shows a clip as soon as you click it, also after a click on an empty part of the timeline. Before, it stayed on Project.
- History keeps the versions of a project made a moment ago. Before, all saves less than a minute apart in a new project became one version, so a script emptied by mistake and saved was gone from the list. A save that makes the script shorter now never replaces the version before it.
- The first save of a script also keeps the text as Origami opened it, and text another program wrote is kept before your save replaces it. Before, emptying and saving a script that had no versions yet left nothing to go back to.
- Selecting a named text that is scaled where it is used, such as `stack(title.scale(1.5))`, no longer crashes Origami. Dragging its corner changes the `size` where the text is made.
- After + › text or + › caption the placeholder word is selected in the code, so typing replaces it. Before, the caret stood in front of it.
- Double-clicking a text in the picture whose words were changed in the code but not saved says to save first. Before, it said the words were not in quotes.
- The clock at the end of a video no longer jumps back by a second when the length is not a whole number of frames.
- `video("` and the other file names no longer suggest `.js` scripts.
- A dragged edge of a clip snaps to the edges of other clips, the start and the playhead, so music can end exactly with the video. Before, only a whole clip did. Hold cmd to place the edge freely.
- Splitting or duplicating a video no longer adds empty sound tracks when another video overlaps it later.
- Dragging a clip to another track keeps the project's size, by writing `settings({ size })` in the script when the size would change, as deleting a clip already does. Before, an upright project could turn landscape.
- A value typed in Adjust or Motion is set only when all of it is a number, with or without the unit the field shows. Anything else, such as `-12 dB`, `1/2` or a speed of 0, leaves the script as it was, and the status bar says so. Before, only the digits were read: `-12 dB` made a clip silent, and a speed of 0 made it a thousand times longer.
- Deleting, cutting or duplicating one subtitle of an `.srt` file says that the file is the place to change it. Before, the status bar said that the line holds more than subtitles.
- A title, shape, video or picture shown at the same time as a video or picture lies on the track that matches the picture: what is drawn on top is higher in the timeline. Before, a title could lie above a video that covered it. A title or shape can now be dragged over or under a video, as videos already could.
- A clip that cannot go to the track it is dragged to says why in the status bar.
- A dropped file, a paste, a new title, caption or drawn shape and a voiceover no longer break a script whose lines are indented, that has several statements on one line, or that ends in a function. Before, `stack(` could be written in front of a `const`, and the script stopped with a `SyntaxError`. When a script has no safe place for the new clip, it stays as it was and the status bar says so.
- The bar with keep mine and use disk says that your code differs from the file on disk. Before, it said that the file had changed while you were editing, also after a crash or force quit when nothing had touched it.
- A caption or text stays selected when its words are changed in the code, whatever they are, also when a control in Adjust is dragged before the script is saved. Before, Adjust could jump to Project.
- A clip keeps its track when the gap before it is closed or when it is dragged along that track. Before, it could jump back to a track it had been on earlier.
- Muting music that goes on after the picture no longer makes the video shorter. The timeline and the exported video end where the music ends, black and silent after the picture.
- Cmd+D, which dissolves in other editors, still duplicates, and the status bar then says which key dissolves here: `duplicated · dissolve is ⌘T`.
- Two new commands remove a clip from its start to the playhead, or from the playhead to its end, and the later clips on its track close the gap. They have no key until you choose one in Settings › Keyboard. See [Trim to the playhead](editor.html#trim-to-the-playhead).
- Splitting a clip, or trimming it to the playhead, no longer writes over changes you typed in that clip and have not saved. Nothing changes and the status bar says to save the script first. The same goes for dragging the left or right edge of a clip and for typing its length in Adjust.
- While a menu is open, letters and other plain keys do nothing in the project. Before, they moved the playhead or cut a clip behind the menu. Esc closes the menu.

### Dec 29

- A clip dragged to another time or track is the selected clip afterwards, as in other editors, also after undo and redo. With several clips selected, dragging one of them still moves them all and keeps the selection. Escape during a drag leaves the selection as it was, and trimming an edge or dragging a fade dot or the volume line does not change it. Before, the clip selected earlier stayed selected, and after a drag to another track the outline could jump to a different clip.
- The dot of a fade sits where the fade ends, or where a fade out begins, and dragging it by a second changes the fade by a second. Before, it sat halfway along the curve and the fade changed twice as fast as the drag.
- A new Adjust tab beside Assets changes a clip with sliders and buttons: Fit or Fill, volume, mute, speed, backwards and five colour values. With several clips selected it changes all of them, and its Project side sets the project's shape, size and frames per second. See [Adjust](editor.html#adjust).
- The controls in the Adjust tab can be chosen. "+ Add control" adds Blur, Vibrance, Highlights, Shadows, Whites, Blacks or Faded film, and a right-click on a control hides it or restores the first set. The choice is kept for all projects and never changes a script. See [Choose the controls](editor.html#choose-the-controls).
- A muted sound stays on the timeline, so it can be selected and turned on again. Its waveform is flat. Before, it disappeared from the timeline.
- A selected text, caption, image, video or shape can be resized by its corners in the picture. The opposite corner stays in place. Text changes its `size` and stays sharp, everything else changes its `scale`. See [Resize by a corner](motion.html#resize-by-a-corner).
- A shape that grows from its middle still does after it is dragged in the picture. Before, the first drag made it grow from its top left corner.
- Files can be added without a mouse: Tab goes to Assets, the arrows pick a file and Enter puts it at the playhead. Pressing Enter for several files lines them up. See [Assets](editor.html#assets).
- Cmd+K and cmd+B, which split a clip in other editors, now say in the status bar which key splits here, and that Settings can make it another single key without cmd. Before, nothing happened.
- A click in the empty space below the code puts the caret at the end of the code. Before, it did nothing, and the letters typed next ran shortcuts such as full screen and split.
- A video or picture dragged up or down changes track. Dropped over a clip it overlaps it lands on the track above it, dropped under one it lands below, and the script moves its item in the `stack` to match, so the higher track is on top in the picture too and the tracks are the same after the project is opened again. A clip left on an upper track comes down when dropped on a free stretch below. A taken place is not overwritten: the clip lands on the nearest track where it can rest. The sounds of the videos follow them, music and voice-overs stay on their tracks, and empty tracks close up. A click or drag on another clip straight after the drop does not lose it. Before, a drag up or down only changed the time. See [Tracks](editor.html#tracks).
- Each sound in the timeline has a line at its volume. Drag it up or down, from silent to twice as loud; the waveform follows, also for a volume written in the script. With several clips selected, all change by the same ratio. See [Timeline](editor.html#timeline).
- Cmd+T, or Dissolve into next in a clip's right-click menu and in the Edit menu, mixes the selected clip into the one that follows it. See [Dissolve two clips](editor.html#dissolve-two-clips).
- A key pressed before the timeline has read the script again, such as cmd+d straight after cmd+z or cmd+v, is kept and done as soon as the script has been read, in order, on what is then selected. A key held down stops as soon as it is let go. Before, it could change a clip that was not selected. After deleting a selection nothing is selected, and duplicating or pasting a merged group selects the whole copy.
- End, then cmd+v, pastes exactly at the end of the timeline, as a file dropped on the picture there already did. Before, the paste started one frame early, overlapped the last clip and went to a new track.
- With several clips selected, a looped clip, a matte and the clips inside a merged group move once with the rest. Before, they moved two or three times as far. Moving a selection towards the start stops all its clips together, the selection ends when the Motion or Graph tab opens, and Edit › Split at Playhead waits while the picture fills the screen.
- Duplicate selects the copy, so pressing cmd+d several times lines the copies up one after another. Before, the original stayed selected and every copy landed at the same time.
- An empty project shows a black frame at its size, with a line in it that says how to begin: drop a video, or press the type key to add a title. The line is never part of the video, and goes away with the first clip.
- A new project starts with an empty timeline. Before, it started with five seconds of white, which ended up in exports. Drop a file, add a title, draw a shape or record a voiceover to begin; playing or exporting before that says there is nothing yet. Projects you already have do not change.
- The first video sets a project's size only when nothing else can be seen in it. A sound does not count. When something can, the project keeps its size, by writing `settings({ size })` in the script. Before, a small video added after a title shrank the project, and the title no longer fit.
- In the Motion tab every clip's name stays beside its own bar down to the end of the list, and the tab opens at the selected clip. Before, open titles, rectangles and lines pushed the names below them out of step, and the last clip could not be reached.
- The code panel can be hidden and shown, with a button at the top right or View › Show or Hide Code Panel. The picture and the timeline take its space, and Origami remembers the choice. See [Layout](shortcuts-and-settings.html#layout).
- When an export is done, a box says "Export finished" with the name of the file, Show in Finder and Open. It stays until you close it and does not interrupt typing. Before, only a line at the bottom of the window said so.
- Several clips can be selected: shift+click adds a clip or takes it out, and a drag from an empty part of the timeline draws a box that selects the clips it touches. Delete, Shift+Delete, cut, copy, paste, duplicate and a drag then change all of them in one undo step and keep the time between them. If one of them cannot be changed, none is, and the status bar names it. Trimming, Split and the Motion tab use the last clip clicked.
- A number in the Motion tab can be typed: click it, type and press Enter. Before, it could only be dragged.
- Delete on an empty part of the timeline removes nothing. Before, it removed the clip under the playhead.
- Shift+Delete, or Delete and Close Gap in the Edit menu and in a clip's right-click menu, removes a clip and moves the later clips on its track earlier. Clips on other tracks stay. See [Close gaps](editor.html#close-gaps).
- A click on the empty space between two clips selects that gap, and Delete closes it. Before, Delete did nothing there.
- Of two videos or images shown at the same time, the one drawn on top is always on the higher track.
- The last clip can be deleted, which leaves an empty timeline.
- Files dropped together line up one after another, with sounds in a run of their own. Before, they all started at the same time, each on its own track. A dropped file snaps to the start, the playhead and the edges of clips, and one that cannot be read is named and left out.
- Files dropped on the picture go on the timeline at the playhead. Before, nothing happened.
- A file dropped or imported a second time is listed once in Assets.
- Clips stay on their track while you edit others, and clips that follow each other share one.
- Deleting or moving the clip a project takes its size from keeps that size, by writing `settings({ size })` in the script.
- Dragging the left edge of a clip in a `stack` moves its start and leaves its end where it was, as in Premiere Pro. Before, the start stayed and the end moved.
- Clips written over several lines can be copied, cut, duplicated, split and deleted, and the outline of a shape follows it when it is scaled or turned.
- A new title is there as soon as you click, even with the playhead at the end of the video, and Escape or quitting keeps the words you typed. It is as large in proportion as 72 pixels in a 1080p picture, and black where the picture is nearly white.
- A shape drawn with the pencil goes on the timeline at the playhead, black where the picture is nearly white. Before, it was only written in the script and could not be seen.
- The export dialog shows the most space the file is likely to take. Before, the finished file could be more than twice the size shown.
- An export name ending in another type, such as `.mp3`, is saved as a video with a note, and a path starting with `~/` goes to your home folder.
- Home and End go to the start and the end of the video. While you type in the code they still move the caret. Like every shortcut, they can be changed in Settings, and a key you had already given to a command stays with it.
- The up and down arrows go to the previous and next cut, as in Premiere Pro, Final Cut Pro and DaVinci Resolve.
- Edit has a Split at Playhead item, which does what the S key does.
- Cmd+I and File › Import… pick files to copy into the project, as the Import… button in Assets does.
- The selected clip stays selected while the playhead moves inside it. Before, stepping one frame let it go, and the next split or delete could change another clip.
- A clip dragged, trimmed or dropped right after another starts on the exact frame. Before, its start could be rounded up, which left one black frame at the cut.
- A drag on the picture that misses a clip no longer starts playback. A click still does.
- L plays and, pressed again, goes up to 2x, K stops, and J jumps back one second. Playing backwards does not exist yet.

### Dec 27

- An Assets tab beside the script lists the project's videos, sounds, pictures and captions, as Compact, Detailed or Gallery. Rest on one to preview it, drag it onto the timeline to use it, and drop files from Finder on the list, or use Import…, to copy them into the project. Each file shows how much of it is copied. See [Assets](editor.html#assets).
- A comment belongs to the clip under its spot and follows it when the clip is moved, trimmed or retimed, or when lines are added above it. When the clip is deleted, the comment stays in the list at its last time, marked unplaced. See [Comments](editor.html#comments).
- Each export starts a review round. Origami keeps the script as it was, as a version named like `round 2 · trip.mp4` in History, and writes `trip.mp4.origami.json` beside the video. At the next export, an open comment whose clip's lines changed since the last round is marked as changed, for you to verify or open again.
- An agent answers a comment with a few words, shown beside it, and the comment stays open until you verify it. Before, the agent checked the comment off itself.
- File › Import Notes… reads comments made on one of your exports: a Frame.io comment CSV, any CSV with a time and a comment column, a DaVinci Resolve marker EDL or FCPXML markers. Each lands on the clip that played at its time in that export. `origami notes import` does the same in a terminal, and `origami notes export` writes your comments as CSV, EDL or FCPXML.
- `origami mcp <script>` gives an agent the guide, project, timeline, frames and comments of one script while Origami is closed. See [Without the app](using-an-agent.html#without-the-app).
- Removing all saved versions or the 3D plugin, resetting all settings and exporting over a video that already exists ask in a dialog inside the window. Return and Escape cancel, and only a click on the button acts.
- Code suggestions can be clicked, menus scroll when the window is short, hover tips stay inside the window, and selecting code with the pointer past an edge of the code keeps scrolling.
- A song with cover art loads as a sound. Before, it was taken for a video.
- A file with several sound tracks plays the one marked as its default, in the preview, the waveform and the export. Before, it always played the first.
- Exporting a project twice gives sound of the same length. Before, up to 30 ms of silence at the end could be missing from one of them.
- A clip cut from the end of a video whose picture starts after its sound exports the frames the preview shows. Before, the export showed earlier ones.
- An export notes a damaged video also when the check of another video in the project never finishes.
- A font file replaced while Origami is open shows in the next export, also when no frame was drawn in between.
- Faster exports, with the same picture: a merged group is drawn once while everything in it holds still, a text is measured once instead of on every frame, and plain 3D shapes the camera cannot see are not drawn. 500 lines of scrolling code export with about 40% of the work, and a flight over a low-poly terrain with about half the work and under half the memory. A 10-minute export with 300 sounds takes under half the work.

### Dec 26

- `dissolve()` between two clips of a `cat` mixes one into the next, like a cross dissolve in Premiere: 1 second unless given a length, centred on the cut, easing in and out, with sound at constant power. The `cat` keeps its length, and each clip keeps its animation where it was; a trimmed video plays the footage outside its trim and holds its end frame where the file has none. The two clips are mixed as whole pictures, so text, shapes, see-through media and groups dissolve without a dip. See [dissolve](arranging.html#dissolve).
- A video file whose picture starts more than 25 ms after its sound begins at its first picture, as in Premiere Pro: the sound before it is not played and the clip is shorter by that time, in `video` and in `sound`. Before, the picture started at once, its sound came late by the gap, and the last picture was held at the end.
- A trim on such a file now counts from the first picture, so an existing trim starts later in the file by the gap. One that reached into the last part of the old length can now be past the end and stop the script, as in "trim starts 3.2 seconds in, but late is only 3 seconds long": move the trim earlier by the gap.
- `reverse()` plays a video or a sound backwards, sound included, like Reverse Speed in Premiere Pro: `video("surf.mp4").trim(2, 5).reverse()`. The clip keeps its place and length, and the preview and the export show the same frames in the opposite order. On the timeline its pictures and waveform follow, and its edges trim and its splits cut the part of the source that plays there.
- A clip at another frame rate than the project's, or sped up, shows the source frame that is on screen at each frame's time, as Premiere Pro does: 24 fps footage in a 30 fps project plays `0 0 1 2 3 4 4 5` where it played `0 1 1 2 3 4 5 5`. For such steady footage the order no longer depends on the file's container (AVI and MKV match MP4), and the preview and the export agree for AVI files sped up by more than 1 %. Recordings whose frames come a little early or late step as evenly as steady footage, and those that fit no steady rate play as before. Steady footage at the project's own frame rate, or within 1 % of it, such as 29.97 fps footage in a 30 fps project, exports the same frames as before at normal speed, also when the clip starts between two frames. The exception is AVI files, where the export could open such a clip on its second frame, ahead of its sound and keyframes: it now opens on the first.
- A file with several sound tracks plays the one it marks as the default, in playback, the waveform and the export, or the first when none is marked. Before, the first always played.
- A 3D clip that is still moving on its first or last frame has its full motion blur there. Before, those two frames had about half of it, so a looping film hitched at its seam. Keys that begin or end on that frame hold outside it, as in After Effects.
- A 3D clip that turns through edge-on is blurred smoothly on that frame. Before, it showed separate steps.
- Many small 3D clips that fly fast with motion blur on, or clips outside the frame whose shadow is not seen, no longer make the whole scene be drawn more often. The edges of larger moving clips can look very slightly different.
- The fade of a picture made with `image` steps at the project's frame rate in an export, as in the preview. Before, an export at 30 fps repeated one level every six frames.
- The fade of a video whose frame rate or speed differs from the project's steps once per output frame in an export, as in the preview. Before, it stepped with the source's frames: on a clip at half speed every level showed twice.
- A picture, text or shape that ends between two frames stays for its last frame in an export, as in the preview. Before, that frame was missing, which showed as a black flash at a cut between two pictures.
- An export with a solid colour filling the frame under other clips has square pixels. Before, some players showed a 1920x1080 film squeezed to 1080x1080, and a 1080x1920 one stretched to 1920x1920.
- Every export is in Rec. 709 and says so. Before, an export of only text, shapes, pictures and solid colours was written with the older BT.601 colours and no label, so HD players showed it with shifted colours: `#c02040` came out as 205, 50, 63 instead of 192, 32, 64.
- A video without colour tags that is at least 1280 wide or taller than 576 is read as Rec. 709 in the preview, in thumbnails and in every export, as players do. Before, the preview and exports with a dissolve, 3D or an effect showed its colours shifted.

### Dec 19

- The project's name at the top left of a window opens a list of this project, the projects opened recently and Open…. Another project opens in a window of its own, and one that is already open comes to the front.
- Each window holds one project. Closing a window closes only that project, Origami quits when the last one closes, and Quit asks in each window that has unsaved changes. `:q` closes the window. Settings changed in one window reach the others when they come to the front.
- A project is shown by its folder's name when its script is called `edit.js`, in the title bar, the launch screen and Open Recent. Before, every such project showed as `edit.js`.
- 3D plugin 0.1.1, which Origami offers in Settings, under Plugins: a model reads only the plain files it names, and films with motion blur render about 40% faster. It is signed by Origami's developer team, which 0.4.0 and later require.
- Following a centred clip, as in `b.pos(a.pos)`, follows the point `a.pos` places: its middle. Before, it read the top-left corner, so a layout that follows a centred clip moves.
- Scripts load faster where keys are multiplied, as in `.scale(keys(...)).scale(0.8)`, and where keys use a `bezier()` ease.
- `delay(a.scale, 0.5)` holds back a followed value, like After Effects' `valueAtTime`, and a `keys` value can be read inside a function as `k(t)`.
- Text sets up to 9% narrower: letter advances are no longer rounded up, so centred and width-dependent text in existing projects shifts slightly, and wrapped text can fit one more word on a row.
- Letters scaled past about 3x, and groups zoomed 4x or more, no longer have hard, cut-off edges.
- At a jump, such as a `step` key or a function of time that wraps round, motion blur shows the clip in both places instead of smearing across. A `step` key on a parent and any jump in a followed value are still smeared. See [motion blur](space.html#motion-blur).
- 3D clips are drawn at the size they show on screen, so far layers use much less memory, and a huge 3D clip that casts no shadow is drawn soft instead of refused.
- Out-of-focus points in depth of field blend into soft discs instead of dots or slanted strokes. Scenes with depth of field render about 12–38% slower.
- The top, front and side views frame the whole scene over the timeline and hold still as it plays. Lights no longer shrink the scene.
- Clips sharing a function that uses `Math.random()` or `Date.now()` each get their own numbers again, also when the script calls `Math.random()` before it makes them.
- Faster exports: many small mattes about 7x, glow about 2.7x, dashed strokes about a third, motion-blurred 3D about 2x, and curved paths that move no longer slow down with the square of their length. Scripts with tens of thousands of animated values use every core.
- Working out a script's animated values stops at the documented 30 seconds; a large script could stop sooner before. Quitting Origami or the `origami` command also stops scripts still running in the background.
- A trim shorter than 0.04 s keeps its length, and one that starts inside a video's last frame shows that frame instead of nothing.
- These stop with an error on their line instead of doing something else: a second matte on a clip (a misspelt mode gets a guess), two numbers in `scale`, an animated colour, a picture setting on a sound, a dash without a width, `dashOffset` without a dash and a speed outside 0.001 to 1000. Opacity outside 0 to 1 is raised or lowered to fit, with a note.
- Resting the pointer on a line that ends in an accented letter, an emoji or another non-English character no longer closes Origami.
- Unsaved code from a crash is offered back even when another program changed the script afterwards.
- Saving twice while a slow script runs no longer shows a conflict with your own save.
- While a conflict is open, dragging clips, points and controls, pasting, starting a voiceover, dropping files and finishing a shape are refused with a message. Before, some of them changed the script and accepting a side could remove the wrong lines. A voiceover finished then is kept in `voice`, and the message says how to add it.
- A new project cannot be created while a voiceover is recording. Before, the take was added to the new project.
- Pressing Quit again while Origami asks about unsaved changes no longer asks a second time after Cancel.
- Saving no longer replaces a change another program made while the script was still running. The two are merged, or shown as a conflict.
- An export name keeps everything after a dot: `cut v1.2` is saved as `cut v1.2.mp4`.
- A crash in a session started with `ORIGAMI_NO_TELEMETRY` is no longer reported the next time Origami opens.
- Help › Copy Agent Setup Command connects Claude Code in every folder, and agents can read the 3D page.
- **Changes existing projects:** `fade` written after `loop` fades once over the whole clip, not on every repeat. For the old look, write `fade` before `loop`.
- **Changes existing projects:** a caption without a `size` scales with the frame. It stays 44 pixels at 1080p, wide or tall, and is smaller in a smaller frame and larger in 4K. For the old size, write `{ size: 44 }`.
- **Changes existing projects:** `rotateX` after a camera's `follow` tilts the camera from looking along the path. Before, it replaced that pose, so `rotateX(65)` is now written `rotateX(-25)`: subtract 90.
- **Changes existing projects:** sound that starts partway into its file plays at its own time. Before, it was moved to the start of the clip.
- A clip with a matte sorts by distance with the other 3D clips and is blurred by the camera's `aperture`, so what is in front can change.
- **Changes existing projects:** a `stack` in which no clip has a length has none itself: its clips last until the longest clip around it ends, or 5 seconds in a `cat` or on their own. Before, it ended where its last clip started, so that clip never showed. For the old length, write `for` on the stack. A clip that starts once its stack has ended is named in the status bar.
- `fade` on a merged group fades its sound with its picture.
- A long reason for a failed export is cut short in the status bar, so "esc dismisses" and the playhead's time stay in view. Undo and redo clear the last message there. Dismissing the error no longer brings back the export's progress, and a long file name no longer pushes "Choose…" out of the export dialog.
- A merged group can be scaled up as far as you like. Before, one scaled past about 5.6 times at 1080p stopped the script with an error about its size.
- Captions from a file whose times overlap are stacked instead of drawn over each other.
- Closing a window while its export runs stops the export, also when another window stays open.
- With "Reload when the script changes on disk" off, a change on disk asks which code to keep. Before, it was merged into unsaved code.
- A clip copied in one window pastes in another, with the files and values it names.
- Pasting a clip into another project is refused, with the reason, when its file or font name is put together from other values in its script, or when a name inside the clip is also a value in that script.
- The project list at the top left closes when something in it is clicked, and long project names stay inside it.
- Opening another project closes the hover preview first. Before, the window could wait for a preview that was still being drawn.
- A function of time shared by many clips is worked out once also in a script that holds more than 220 MB. One with 1,000 clips and a 300 MB string loads in 0.48 s instead of 15.2 s.
- Clips, and letters animated with `each`, that zoom to less than 0.6 of their largest size keep small text, thin lines and photo detail together instead of breaking into dots that flicker. A `scale` that never changes is drawn as before.
- Text and shapes outside the frame are no longer drawn, flat or in 3D, except 3D ones that move with motion blur on. A chat of 1,000 messages exports with about half the work and a fifth of the memory.
- Playback started inside a sound's fade-out is as quiet as the export there. Before, it started at full level.
- Fades show on the timeline as a curve on the clip. Point at a clip and drag the dot on the curve sideways to change the fade's length, or up and down to bend it. Dragging a dot in from a corner makes a fade. In a script, two more numbers bend a fade, as in `.fade(1, 2, 0.7, 0.3)`; without them it stays a straight line.
- HEVC videos that are rotated, as phones record portrait, or marked as HDR10 or Dolby Vision export. Before, an export of only cuts, titles and colour stopped with "No such filter".
- Rotated 10-bit HEVC videos, as phones record HDR portrait, show upright in the preview, in thumbnails and in exports. Before, the preview, thumbnails and exports with 3D, dissolves or turned shapes showed them on their side and stretched.
- An export notes a damaged MKV video also when it is rotated or marked as HDR10 or Dolby Vision. Before, its picture stood still from the damage on without a word.
- The Editor docs are split in two: Editor, and Shortcuts and settings.

## 0.4.0 (Dec 18, 2026)

### Dec 14

- Origami installs and runs the 3D plugin only when it is signed by Origami's own developer team.
- The `origami` command, started through a link, always uses the ffmpeg and 3D plugin that ship with Origami.
- A coding agent can open a script only when no other account on this Mac can change it, and not from a network share or a drive that ignores file owners. You can still open such a project yourself.
- The agent server closes connections that send nothing for 30 seconds.
- A 3D render past 4 GB stops with "the 3D model used too much memory".
- A script's worker processes count toward its memory limit.
- A text or clip name over 10,000 characters is an error on its line. Very long errors and notes are shortened in the status bar.
- Typing a file path in a folder with thousands of files suggests names faster.
- Reopening a project no longer scans its camera files for keyframes again.
- Rotated, scaled and animated layers draw faster, and opaque colour backgrounds cost almost nothing.

### Dec 12

- Help › Report a Bug… opens your mail program with a message to support@origami.video that already holds the Origami version, the macOS version and the chip, and says where the crash log is. Help › Show Crash Log shows the log in Finder, or the Logs folder when there is no log yet.
- After a crash, the launch screen shows one line under the version, "Origami quit unexpectedly last time · Report a Bug", which starts that message. Nothing new is sent. It shows only for a crash written to the log, not after a force quit.
- The crash log never takes more than 2 MB: 1 MB for `origami.log` and 1 MB for `origami.log.old`. Before, it moved aside only once it passed 4 MB. Besides crashes it now records a failed export with the end of ffmpeg's output, a missing ffmpeg, a failed plugin download, a failed save and a failed recovery copy. Script errors are not logged, no script text is written, and the home folder is written as `~`.
- A crash report, sent only after a yes, names the place of the first crash since the last launch. Before, a crash in a background task was reported with a second, useless place. What a report contains is unchanged.
- A failed export stays in the status bar, in the error colour, until Escape dismisses it or another export starts. Before, the next key press cleared it. While it shows, the first Escape only dismisses it. `origami render` prints the end of ffmpeg's output under "Caused by" when an export fails.
- Origami › About shows the copyright and the licence, and has a Third-Party Notices button that opens the notices that ship with the app.
- With Check for updates on launch switched off in Settings, Origami makes no request when it opens. Before, it fetched the newest version number and hid the answer. Check for Updates… in the menu still works. With the switch off, the notice that a version is no longer supported does not appear at launch either, since nothing is fetched.
- The one-time question about usage and crash reports has a "What is sent" link that opens the new [Privacy](privacy.html) page.
- When a version of Origami is withdrawn after a problem, someone running that version is offered the earlier version it was replaced with, each time Origami opens. Any other version is never offered a lower one. Version 0.3.0 and earlier do not understand this.
- A Mac whose fallback system font is missing or unreadable no longer closes Origami: the text is left out, the status bar says which font could not be read, and an export stops with the same message. A window that cannot be opened at launch gives a message in the terminal and exit code 1, where it used to crash.
- The 3D plugin can say which Origami it needs. When the plugin on origami.video needs a newer Origami than the one running, nothing is downloaded and Settings says "This plugin needs Origami X or later". Versions before this one do not check.
- Three libraries Origami is built with, `serde_json`, `libz-sys` and `url`, are updated past published security advisories.
- Large scripts are quicker to work in: the timeline and the Motion and Graph tabs draw several times faster. Measured without a window on an 8-core Mac, a window frame of a script with 800 shapes took 21.9 to 28.4 ms on the timeline and now takes 3.8 to 4.9 ms, the Graph tab of a 3,000-line script 78 to 91 ms and now 9.8 to 11.5 ms, and the Motion tab on a clip with 400 keys about 90 ms and now under 6 ms. One key typed into the 3,000-line script took 17.4 to 18.8 ms and now takes 9.5 to 12.7 ms.
- Scenes in 3D draw faster, with the same pixels. On the same Mac, 20 turning texts that cast shadows under a spot and a sun at 1080p went from about 31 ms to about 18 ms a frame, 120 cards that cast shadows from about 48 ms to about 21 ms, and 400 cards in depth from about 80 ms to about 44 ms.
- A group stepped to a lower frame rate with `fps` is drawn once for each frame it holds instead of on every frame of the preview. A stepped look at 12 fps went from 58 to 67 ms a frame to about 3 ms, and its export from 4.0 to 4.6 s to 1.8 to 2.0 s. Such an export peaks 40 to 55 MB higher, because the held frame is kept.
- Lines drawn with a `width`, `blur`, `levels`, `noise` and `roughen` draw 10 to 25 percent faster, with the same pixels: a frame of 40 such lines took 17.4 to 23.3 ms and now takes 14.5 to 16.9 ms.
- Exports with a still picture, a solid colour or many sounds finish sooner, with the same picture and sound: one still photo, 2.9 s to 1.6 s; a colour that starts late, 2.3 s to 1.3 s; 160 sounds, 5.5 to 5.7 s, now 4.0 to 4.3 s. A 4K export over a solid colour went from 3.1 s to 2.4 s but peaks about 125 MB higher (98 to 113 MB, now 226 to 238 MB).
- An export with several films that overlap takes far less memory: a three-camera cut with music peaked at about 2.5 GB and now peaks at about 0.95 GB.
- Scripts with letters animated by `each`, or with long chains of clips that follow one another, evaluate faster: 1,000 letters, 0.27 to 0.34 s, now 0.13 to 0.14 s; 100 clips each following the one before, 0.42 to 0.47 s, now 0.26 to 0.28 s. A project whose PNG pictures are not in `origami.lock` yet opens sooner, because their size is read from the start of each file: an edit with 121 of them took 1.9 s and now takes 1.2 to 1.5 s.
- Jumping around in a video with few keyframes is faster and takes about half the memory: nine jumps in a 10-second film took 5.1 to 6.0 s and now take 4.2 to 4.3 s, peaking at 311 to 356 MB instead of 608 to 626 MB. The first long jump in each video file can take 2 to 11 ms longer, while Origami looks up where its keyframes are.
- Playing a 10-minute project with sound starts its first sound after 37 ms instead of 1320 ms.
- A script that replaces `JSON.stringify` with its own function no longer changes the timeline Origami reads: Origami now writes the timeline out itself. Every other script gives the same timeline as before.
- origami.video/download starts the download only on a Mac. On Windows, Linux, a phone or an iPad, and on an Intel Mac in Chrome or Edge, the page says what Origami needs and has a link to download anyway. Safari cannot tell an Intel Mac from one with Apple silicon, so the download still starts there.
- If the storage behind origami.video fails, the download carries on from the newest release on GitHub instead of showing an error page. An address the site does not have shows the site's own "not found" page instead of a line of plain text.
- The videos on the front page load and play only when they are near the screen, and stay on their still picture when the device is set to reduce motion.
- The docs have a search field. `/` or cmd+K puts the caret in it, the arrow keys and Enter move through the results and open one, and each result leads to the section that holds the match. Only the docs are searched, from an index on origami.video itself that is not fetched until the field is first used.
- On a phone the docs header has a Menu button that opens the list of pages, with the search field above it and the current page's sections.
- The docs have a [Privacy](privacy.html) page, also at origami.video/privacy, that lists every request the app and the site make, what each one carries, what stays on your Mac and how to turn each one off.
- The docs have a [Troubleshooting](troubleshooting.html) page: opening Origami the first time, what to do after a crash and where the log is, exports that fail, files that are not found, the 3D plugin, reporting a bug and uninstalling. The site's footer links to it and to support@origami.video.
- The [text](video.html#text) section of the docs says which writing systems are drawn: Latin, Cyrillic, Greek, Chinese, Japanese and Korean. Right-to-left writing such as Arabic and Hebrew is not joined or reordered yet, and emoji show as empty boxes.

### Dec 11

- A line that will run but is probably a mistake gets an orange underline as you type, and hovering it shows the reason: a loop with nothing inside it that breaks out, such as `while (true)`; a loop whose test nothing inside it changes, such as `while (i < 10)` with no line that changes `i`; and a function that calls itself every time it runs. On a saved script, a line whose value was changed to fit is underlined too, with the note the status bar already shows. A line that has an error shows only the error. See [Problems](editor.html#problems).
- A script may make 100 million loop passes instead of 10 million before it is stopped. A loop of 20 million passes, or 30 loops of a million, used to be stopped as never ending and now finishes. The error now says which it was: "a loop ran more than 100 million times, so the script was stopped: check that it can end" or "a function called itself too many times, so the script was stopped: check that it can end". A loop that truly never ends takes about five seconds to be stopped, where it took under one.
- Lists, strings and a script's own objects keep their methods. `[1, 2].at(0)`, `" x ".trim()`, `list.shift()` and any object of your own with a method named like a clip method, such as `scale`, `speed` or `fade`, used to fail with "not a callable function". A clip method called on something that is not a clip now says so on its line: "line 2: fade is a clip method, and this is not a clip".
- Retyping a text wrapped by a `width` on the picture shows the caret on the row it is in. Before, it was always drawn on the first row.
- The colour picker writes a colour back in the quotes it had. Before, picking a colour for `'#3366ff'` wrote it with double quotes.

### Dec 10

- The colour picker that opens on a hex colour in the script is now a square, with saturation across and brightness down, over a hue slider. White is the top-left corner and black the bottom edge; before, on a hue disc with a light slider, both were hard to reach. A row of swatches holds white, black and the eight colours picked last, and is kept between launches. Grading wheels and curve pads are unchanged.

### Dec 9

- `text` takes a `width`, the widest a row may be as a share of the frame's width: `text("…", { width: 0.8 })` wraps at spaces. A typed line break still starts a row, a word wider than the width is cut between letters, Chinese, Japanese and Korean text wraps between characters, and `align` lines the rows up. Text that fits is drawn exactly as before, and a smaller preview breaks at the same words as the export. See [text](video.html#text).
- Captions wrap at nine tenths of the frame's width, so a long `caption` or a long line of an `.srt` file is now drawn on several rows where it used to run off both sides of the frame. `width: null` puts it back on the rows you typed. `captions("subs.srt", { size: 36 })` takes the options of `caption` for every caption of the file.
- A subtitle with several lines in its `.srt` file shows on several rows, and style marks such as `<i>` are left out instead of drawn as text.
- An option whose name Origami does not know stops the script with an error that names the closest one: `text has no option "colour": did you mean color?`. Before, a misspelt option was ignored and the script ran without it, so a script with one now stops until it is fixed. One options object handed to calls that take different options, such as the same object for `text` and `rect`, is refused when it holds an option one of them does not take.
- `.for()` written after `.loop()` is the length of the whole clip. `.for(1).loop(3).for(2.5)` lasts 2.5 seconds and stops in its third repeat; before, `.loop(n).for(s)` gave n repeats of s seconds each, so such a script now plays at a different length. `.for(10).loop(3)` is still 30 seconds. A total longer than the repeats leaves the clip as long as its repeats, with a note on its line, and a clip with no length of its own, such as `text("a").loop(3).for(6)`, splits the total evenly between its repeats. Dragging an end of a clip written this way on the timeline is refused with a message. See [loop](methods.html#loop).
- `.for()` on a trimmed video or sound cannot run past the trim: `video("v.mp4").trim(0, 2).for(4)` lasts 2 seconds, with the note "for(4) is longer than the trim, which lasts 2 seconds" on its line. Before, it played on past the trim. A shorter `.for()` still shortens the clip. Dragging an end of a video or sound on the timeline removes a leftover `.for()`, which used to make the drag do nothing.
- A matte longer than the clip it cuts ends with the clip. Before, it made the video longer.
- `volume` takes 0 to 1000. A volume below 0, which 0.3.0 allowed down to -1000, is an error on its line.
- `text` and `caption` given nothing, an object, a list or a function are an error on their line. Before, they drew the word "undefined" or `[object Object]`.
- A colour method given a number outside its range, such as a slider value, a `look` amount, a `wheel` or tint amount, or a `vignette` or `hslSecondary` value, is brought to the nearest value in range, and the status bar says so with the line. Before, the number went to the picture as written, so such a clip now looks different. Hues are angles and are left alone.
- `video`, `sound`, `image`, `captions`, `look` and `inputLut` given nothing, or something that is not text, say how the call is written. Before, they said the file "undefined" does not exist.
- More errors name the right line: a method called on nothing, names taken out of nothing as in `const { size } = missing`, and a name that is not defined, wherever they are written. In four test scripts with 464 such mistakes put in, the error named the right line 186 times before and every time now.
- When macOS has not let Origami read a script after 30 seconds, the error names the file and says macOS may be waiting for you to allow access to its folder, instead of "script took too long". A script that cannot be read at all is named the same way. Origami then tries again every second and loads the project by itself once the file can be read.
- A video drawn smaller or larger than its file keeps the brightness of the file. Before, it came out two steps of 255 darker, so a resized video is now that much brighter than in 0.3.0.
- Undo takes back a run of typing instead of one letter. A space, a pause of a second, moving the caret or typing over a selection starts a new step.
- A clip dragged left, a text or shape whose left end is dragged, or a clip nudged with `<` stops at the start of the timeline. Before, the script could be given a shift that put the clip before 0. A clip that a hand-written script starts before 0 can still be moved right.
- Dragging the edge of a sound about a tenth of a second long no longer closes Origami, and the trim start control no longer writes a start at the very end of the file, which the script refuses.
- A saved script with a bracket left open is underlined on the line its error names. Before, the underline was at the bracket, often on line 1, while the message named the last line.
- The window is named after the project, so the Window menu lists it by that name instead of "origami".
- The status bar describes a clip without a file, such as a title, with `.for()` instead of `.trim()`.
- A clip's name stays in view on the timeline when the clip's start is scrolled away.
- The find bar closes when another project opens.

### Dec 7

- Text fields take whatever macOS hands over as text: the emoji picker, dictation, the accents offered when a letter is held, input methods for Chinese, Japanese and Korean, and text expanders. This holds for the code, text typed on the picture, comments, the project name, the find bar, the Settings and font searches and the `:` command line. Before, only key presses arrived, so such text was lost or came out as repeated letters. Holding a letter that has accents now shows the accent menu instead of repeating the letter.
- FLV video plays from its first frame. Before, an export of an FLV was black with only its sound, and the preview was black for the first second.
- A ProRes 4444 video with transparency shows what lies under it in the preview, as it already did in the export. An HEVC video with transparency is solid in the export, as it already was in the preview. [Supported formats](supported-formats.html) says which formats keep transparency.
- A mono sound keeps its loudness in exports and in playback. Before, it came out 3 dB quieter in each channel: a mono file at -18.1 dB exported at -21.0 dB and now exports at -17.8 dB. Stereo is unchanged.
- `color()` clips scale and move like other clips: `color("#ff0000").scale(0.25).pos(0.1, 0.1)` gives the same box as a `rect` the size of the frame. Before, a colour always filled the frame, so a script that scaled or moved one now shows it smaller or elsewhere.
- A `trim` that ends at or before its start, or starts past the end of the file, is an error on its line. Before, it made a clip 0.04 seconds long.
- `delay(function, seconds)` holds the number the function gives at time 0 until the delay has passed, as `delay(keys, seconds)` holds the first key. Before, the function was called with a time below zero.

### Dec 6

- Jumping to another moment with several videos on screen is faster, because every video's decoder starts at once instead of one after another. Ten jumps took 1.4 s with two videos and now take 1.0 s, 2.7 s with a wall of four and now 1.4 s, and 6.2 s with a wall of nine and now 2.3 s, on a 10-core test Mac.
- Several videos on screen take much less memory, because the decoders share the Mac's cores instead of each starting a thread for every core: the decoders of three playing videos held about 317 MB and now about 155 MB, and those of a wall of nine about 930 MB and now about 325 MB. The pictures are unchanged.
- While playing, the decoder of a file whose clips have all ended is closed, and after ten seconds paused the decoders of files left behind the playhead are closed too. Playing through a list of cuts from 25 files held 626 to 636 MB in decoders and now 218 to 225 MB.
- A clip that would be drawn over 64 million pixels in all, such as `rect(16000, 16000)`, a `video` with `.scale(255)` or a small timeline exported much larger, is an error on its line: "rect would be drawn 16000x16000 pixels, over 16384 on a side or 64 million in all: lower its size or scale". Before, exporting that `rect` took 4.2 to 4.8 GB. A clip no larger than the frame is never refused. A script that 0.3.0 ran with such a clip now stops.
- A `path` takes up to 10,000 points; more is an error on its line. A filled curve through 100,000 points, which used to draw in 3.2 seconds, is now refused.
- `cat` and `stack` nested too deep, as `reel = cat(reel, clip)` in a long loop makes them, say so with the line and the depth and how to avoid it, instead of "script took too long". The depth they take is unchanged.
- Playing after a video or sound file was moved or deleted stops where the playhead is, and the status bar names the clip's line. Before, the playhead jumped to the end with no message.
- An export whose ffmpeg stops taking frames while it goes on reporting the same moment is stopped after 30 seconds. Before, each report counted as progress and the export never ended. An export that is only slow to draw, such as a heavy 3D scene with one frame that takes over 30 seconds, is no longer stopped.
- Shapes with a colour grade, such as many paths with a `duotone`, are drawn straight in their graded colour, and filled paths and stars are filled on every core. A script with 170 moving paths at 1080p went from about 46 ms to about 36 ms a frame, and its export from 5.4 s to 4.9 s. The pictures are unchanged.
- A `path` with straight edges whose points move no longer gets slower the longer its clip is.
- A merged group whose clips stand still keeps its finished picture with its grade and effects, cut down to the part it draws. Before, the effect was worked out again on every frame, also on frames held by `fps`: a merged group with `fps` and an effect went from 12.5 ms to under 5 ms a frame.
- While the preview plays, a blurred clip drawn at half its size or smaller is blurred at about the size it is drawn, which is quicker and very slightly different: at most 10 of 255 on a test project. A paused frame and the export are exact.
- A new project starts as five seconds of white, `color("ffffff").for(5)` inside a `cat` in a `stack`, instead of a dark colour with a "hello origami" title.
- In the docs on a phone, each row of a table is shown as a stack of lines instead of columns one or two words wide, and long code inside a sentence wraps instead of running off the screen.

### Dec 4

- Hold cmd while dragging a clip on the timeline to move it freely, without snapping to other clips, the start or the playhead. See [Timeline](editor.html#timeline).
- A script with an open conflict between your unsaved code and a change on disk always counts as unsaved. Before, when your edit had deleted lines the other program changed, closing did not ask, no copy was kept for a crash, and a second change on disk replaced both sides without a word.
- With the comment tool on, opening Export, New project or the help over the picture brings the pointer back. Before, it stayed hidden behind the dialog.
- origami.video fits a phone: the page no longer scrolls sideways, the header keeps Download in view and has a menu with Docs and Changelog, and text is sized for the screen. GitHub is a black button beside Download at every width.
- The docs examples play real footage, a waterfall and surfers seen from the air, instead of test patterns, and each page loads a still for every example and fetches a video only when it is played. The Methods page went from 21.2 MB to 1.4 MB, Color from 12.6 MB to 2.2 MB and Video from 4.2 MB to 0.9 MB.
- Each code block in the docs has a copy button, shown on hover or keyboard focus and always on a touch screen. Blocks taller than about 20 lines scroll.

## 0.3.0 (Dec 4, 2026)

### Dec 4

- Split, cut, copy, duplicate, delete, move and trim work on a clip that shares its line with others, such as a file dropped into a `stack` written on one line, and rewrite only that clip's own call. Before, each of them said the line holds more than the clip. Moving and trimming go further: they also work on a clip whose call runs over several lines or has a comment after it, and on one made once inside a helper call, a list or a matte. Split, cut, copy, duplicate and delete still ask you to edit the script for those.
- A clip that one call makes several times, such as one made in a loop, stays put when dragged, and the status bar now names the line and how many clips it makes: "rect is one of 2 clips that line 5 makes".
- A clip dragged away and back leaves the script as it was written, with no `.shift(0.0000)` left behind, and a drag that ends where it began adds no undo step. A shift written as a formula keeps it: dragging a clip with `.shift(k * 2)` half a second back writes `.shift((k * 2) - 0.5000)`.
- Dragging a matte written inside another clip's line moves the matte, not the clip it cuts.
- The play clock moves smoothly between the pieces of sound the sound device asks for. It used to move once per piece, every 10.7 ms, so a 60 fps project was shown one frame twice and then skipped the next: 546 to 619 of 708 frames reached the screen on a test MacBook. Its largest step there is now 1.5 ms. It never runs ahead of the sound handed to the device and never steps back. How many frames now reach the screen has not been measured in a window yet.
- A script whose values are functions of time is worked out on every core at once. Re-evaluating a project of 151 clips at 60 fps, which calls such functions 32,903 times, took 506 ms and now takes 156 ms on an 8 GB M3 MacBook; in the app, 496 to 592 ms became 158 to 172 ms. A script without functions of time takes what it did. A function that gives a different number when asked about the same moment twice, such as one that counts its calls or uses `Math.random()`, is noticed and worked out on one core as before. See [Functions of time](motion.html#functions-of-time).
- Exporting a long list of cuts takes far less memory, because the export decodes a few films at a time instead of starting every cut's decoder at once. Peaks on a test Mac: 30 cuts of 1080p, 2.6 GB to 0.6 GB; 60 cuts, 5.1 GB to 0.65 GB; 30 cuts of 4K, 9.0 GB to 0.76 GB. The picture and sound of the exported file are the same, and it takes about as long (8 two-second cuts on an M3 MacBook: 2.73 s, now 2.67 s). An edit with one full-length video under all the cuts is not helped (2.9 GB, now 2.8 GB).
- A preview decoder waiting for its next frame holds about 161 MB at 1080p instead of 211 to 220 MB.
- Shadows in 3D draw faster, with the same pixels. On a test Mac, 20 texts that cast shadows under two lights at 1080p went from about 100 ms to 27 ms a frame; three animated models under two shadow lights take a little over half the processor time they did; five still models went from 24.5 ms to between 6.6 and 8.4 ms a frame. Models that move still play far below real time, because reading their films is the slow part.
- The Export and New project dialogs fit a short window: the buttons stay in view and the choices scroll.
- Help › Origami Docs and the launch screen's Docs link open the docs at origami.video/docs instead of the front page.
- The licence texts that ship with Origami also cover the 33 libraries only the 3D plugin uses.

### Dec 3

- The download is about 13.7 MB instead of 42.3 MB, and the app takes about 41 MB in Applications instead of 90 MB. ffmpeg and ffprobe are now one program, built with only the encoders, output formats and filters Origami uses; it still reads every format it read before. The `origami` command-line tool is no longer a second program but a link to the app, and the disk image is packed more tightly.
- The app works as the `origami` command-line tool under any name when its first word is `ir`, `render` or `frame`, so a link or an alias with another name still works: `/Applications/Origami.app/Contents/MacOS/origami-app render edit.js out.mp4`. See [Command line](basics.html#command-line).
- The JavaScript `Temporal` API is gone from scripts, which made the download smaller. `Date` and everything else in the language work as before.
- `speed` takes 0.001 to 1000 and `volume` takes -1000 to 1000; anything outside is an error on the clip's line. Before, a clip slowed below about a millionth of its speed stalled the export until it gave up after 30 seconds, and a volume in the billions hung it or failed inside ffmpeg. A speed between 0 and 0.001 and a volume beyond 1000, which did work, are now refused too.
- A script that makes more than 100,000 clips stops at once with "the script makes over 100000 clips: loop or repeat less" on its line, and a value animated over more than 10 million frames with "a value that moves for over 10 million frames is too long". Before, loops inside loops making a million clips ran for about 20 seconds and 1.5 GB before the time or memory limit stopped them. A `model` that lasts more than 250,000 frames is refused on its line the same way; a day-long one used to fill 1.5 GB in about two seconds.
- A function of time on a parent, or on a clip that others follow, is now worked out once and shared by every clip that hangs on it or follows it. A function that gives a different answer each time it is called, such as one using `Math.random()`, used to give each child its own jitter and now gives them all the same.
- Escape while dragging a clip on the timeline puts it back where it was. Any other key, or a click of the other mouse button, ends the drag where it is, as one undo step, before the key does its work. Before, a key pressed mid-drag, such as delete or cmd+z, was written over by the next mouse move.
- Fonts take far less memory: Origami reads a font only for the letters a script uses. One Chinese, Japanese or Korean character in a title used to cost about 397 MB and now costs about 36 MB, and a script with a text in each of 372 installed fonts went from 2.65 GB to 248 MB. The letters are drawn exactly as before.
- A coding agent looking at frames no longer makes Origami hold gigabytes: on a 1080p project, asking for frames at random times for a minute left Origami and its ffmpeg helpers at about 2.2 GB, now about 244 MB. A frame the agent asks for takes as long as before (60 ms against 58 to 71 at the middle).
- While another app is in front and nothing plays, Origami stops the ffmpeg decoders it keeps waiting for the next frame, about 700 MB on a 1080p project, and starts them again when you come back. Closing the small player that a triple-click opens frees its frames and decoders too.
- Projects with hundreds of files work when Origami or the `origami` tool is started from a terminal. A program started there may only hold 256 files open at first, so a timeline of 300 clips drew black frames or stopped an export with "Too many open files"; Origami now raises that limit for itself and for ffmpeg, and an export opens a file only when its picture or sound is used.
- Scripts written in a few shapes that grew slow with size now evaluate much faster, with the same timeline as before. Measured on a test Mac: 300 clips with one parent, 852 ms to 64 ms; 300 clips following one clip, 631 ms to 90 ms; 20 clips on a curved path, 17.6 s to 16 ms; a sequence built up in a loop with `reel = cat(reel, shot)` 100 deep, 753 ms to 9 ms; `each("char")` on a text of 1,500 letters, 642 ms to 83 ms; motion held back with `delay` on 200 titles, 267 ms to 122 ms. An ordinary script of 300 clips takes what it did (39 ms, now 38 ms).
- Pressing pause no longer holds the window up for about 40 ms while the sound stops, and play starts the sound from a background thread.
- A clip dragged on the timeline is drawn under the pointer in the same frame as the mouse move, instead of after the script has been saved, read back and worked out again. In the real app the clip trailed the pointer by 19 to 25 ms and now by 7 to 11 ms; the picture still follows 20 to 38 ms behind.
- A window with 2,000 clips on the timeline draws each frame in about 9 ms instead of about 30 ms, and with 300 clips in 3.5 ms instead of 6.8 ms, so typing and scrolling in a very large project keep up.
- A run of pictures that each show for a frame or two plays more smoothly: while the preview plays, the pictures coming up in the next half second are read ahead of the playhead. On one such stretch of a test project the preview showed 27 of 72 frames in time before and 69 of 72 after, on a test Mac that was not busy; on a Mac that is busy with other work it helps less.
- Several clips cut by the same matte, such as six layers clipped to one rounded screen, draw that matte once instead of once each.
- A dashed path with many points or a very wide line draws in a fraction of the time: a dashed curve through 3,000 points took over a minute and now takes 0.15 seconds. The picture is the same.
- A `dash` or gap under half a pixel is raised to half a pixel, and the status bar says so. Before, `dash: [1e-9, 1e-9]` cut the path into billions of dashes and used 2 GB within a second. A `dashOffset` too large to count from draws no dashes, where it used to fill the memory.
- An export no longer stalls for ever at the point where the picture ends and a sound runs on. It happened now and then, more often the faster the frames were drawn.
- A `star` that does not move exports. Before, any export holding one stopped with "Invalid file index 0 in filtergraph"; the preview was right.
- A clip larger than ffmpeg can take as one picture, such as 16384 by 16384 pixels, stops the export with an error on its line before ffmpeg starts, instead of failing inside ffmpeg with "Picture size is invalid".
- A text, shape or image placed absurdly far below or above the frame, such as `.pos(0.5, 1e21)`, draws nothing. Before, it closed the preview with an internal error.
- A clip in 3D whose picture has no width, such as `text(" ").rotateY(20)`, draws nothing. Before, it stopped the preview, `origami frame` and the export with a division by zero.
- Escape after the type tool removes only the new text. Before, when another program had saved the script while you typed, Escape undid that program's change and wrote the old script over its file.
- A clip, a Motion value or a colour slider held with the mouse while another program saves the script, or while an agent opens another script, is let go. Before, the next mouse move wrote the script as it was at the press over the newer file, or over the other script. Undo still leads back to the script as it was before such a drag.
- Dragging a clip's left edge past its right edge stops 0.04 seconds before it. Before, `trim(0, 0.2)` on a one-second file could become `trim(0.96, 1)`, a sliver from the end of the file.
- The first window opens inside the screen on displays narrower than 1512 points, which includes 13-inch MacBooks. Before, its left edge, with the close button, could be off screen, and on some non-Retina screens everything was drawn at half size in a corner.
- A number that is part of a sum, such as `trim(14/10, 14/10 + 0.1)`, gets no slider and no false "the file is only … long" warning.
- The caret stays inside the code when a reload or an undo leaves the script shorter than where it stood.
- Escape closes the microphone, +, ⋯, follow and chip menus, as it already closed a clip's menu, and takes the caret out of the code while a change from disk waits for an answer.
- Help › Copy Agent Setup Command says "no agent can connect" when another program, such as a second Origami, holds the port, instead of copying a command that reaches the other one. Settings, under Agent, picks another port.
- `get_frame` on a very wide and flat video, such as 16384 by 2 pixels, gives a picture instead of stopping the preview.
- Errors that name a clip use its first 40 letters on one line, so a long or many-lined text no longer buries the reason. `delay(5, 0.3)` and `settings({ shutter: [] })` now give their error with its line.
- Playing when the sound device refuses the stream, such as one unplugged a moment before, no longer leaves a stopped ffmpeg behind for each try.

- PNG pictures in the preview are decoded once instead of twice, so runs of single-frame pictures play more smoothly still: on an 8 GB M3 MacBook that was busy with other work, the same stretch showed 59 to 68 of 72 frames in time where it showed 35 to 64 before. It is not yet fully smooth there.
- Blurs draw faster, with the same pixels: a frame with four blurred clips took 16.1 ms and now takes 10.9 ms on a test Mac.
- Shapes much larger than the picture, such as long speed lines and big backdrops, draw and export several times faster and take far less memory, because only the part that can reach the frame is drawn and kept. A script with 170 animated lines went from 195–209 ms to 33–36 ms a frame on an 8 GB MacBook, and from 1.8 GB to about 0.3 GB at its peak.
- A merged group whose clips all stand still is drawn once and reused while it stays on screen, so switching groups on and off with opacity is cheap.
- Split also cuts text, pictures, colours and shapes in two at the playhead.
- The timeline scrolls a little past its end.
- Clicking a clip on the timeline scrolls the code to that clip's own call and outlines it, even far along a long line.
- Sliders name what each number means: `fade` shows in and out (in & out for one number), `trim` from and to, `pos` x and y, and a one-number call such as `exposure` its own name, instead of 0 and 1.

### Dec 2

- The code of every clip under the playhead is marked with a thin bar in the clip's colour beside its lines, both where the clip is made and where it is used, so you can see which lines are on screen now.
- Drop video, sound, picture or `.srt` files from Finder onto the timeline: each is added to the script at the time you let go, named after the file. While you hold them, a dashed outline as long as each file shows the lane it will land in. See [Timeline](editor.html#timeline).
- Comments for agents: click the speech bubble beside the ✎ or press `c`, then a spot in the picture, where the pointer is a blue teardrop, and type a note pinned to that moment. The bubble beside the gear lists them; click one to go to its frame, check it off or delete it. Checked-off comments stay off the picture unless clicked in the list. A coding agent reads them with `get_comments`, each with its frame and the spot ringed, and checks them off with `resolve_comment`. See [Comments](editor.html#comments).
- `model` also reads FBX (`.fbx`) and OBJ (`.obj`) files.
- `light()` is a new clip, posed like a camera: a parallel, spot or point light that shades models. See [light](space.html#light).
- Shadows, as in After Effects: `light({ shadow: true })` throws them, `.casts()` makes a clip or model cast them and `.accepts(false)` or `.accepts("only")` changes how a clip takes them. They fall from models on themselves and on clips, from clips on models, and from clips on clips, in the shape of what is drawn. See [Shadows](space.html#shadows).
- `m.camera()` and `m.light()` take the cameras and lights out of a model file as clips that ride the model and follow the file's animation. See [Cameras and lights from a model file](space.html#cameras-and-lights-from-a-model-file).
- A `model` is now a real 3D layer. It is sorted by distance among the clips in 3D pixel by pixel, so a clip can pass behind one part of it and in front of another and cut through it along the true line. It takes the camera's depth of field, as soft as a flat clip at the same distance, and motion blur from `shutter`. The plugin now writes a second film with the model's distances beside each film, so models are rendered once more after updating.
- Models with skinned characters and morph targets move, glass bends the parts of the model behind it, and iridescent materials show their colours.
- `model("fox.glb", { animation: "Run" })` plays the animation of that name. Without it the first animation in the file plays.
- Depth of field inside one model follows its depth: a blurred part in front spreads over a sharp part behind it, and a sharp part in front no longer bleeds into a blurred part behind it.
- Blender scenes are no longer read, so Origami needs no other app installed: `model("case.blend")` stops with `model() reads .glb and .gltf files: export this one from Blender as glTF`. The `engine` option is gone with it.

### Dec 1

- 3D objects: `model("case.glb")` shows a glTF file (`.glb`, `.gltf`), placed and turned like any clip and seen through the camera. A model starts out half the frame wide whatever size its file was made at; `unit` keeps its real size instead. Models are drawn by a separate 3D plugin from Settings, under Plugins, and are rendered again whenever the camera or their own motion changes. See [3D](space.html#model).

## 0.2.0 (Dec 1, 2026)

### Nov 27

- Agents: a coding agent such as Claude Code can now ask the open app what the script language can do, which project is open, where the playhead is, which clip is selected, whether the script has an error and what a moment of the video looks like. Help › Copy Agent Setup Command copies the one line that connects Claude Code. The agent still edits the script file itself; Origami only answers, on `127.0.0.1:47600`, while it is open. See [Agents](using-an-agent.html).

### Nov 28

- Clicking the version on the launch screen opens that version's release on GitHub.
- When the script changes on disk while the code has unsaved changes, Origami now merges the two. Changes to different lines are both kept with nothing to answer. Where the same lines changed, the code shows your lines and the incoming ones together, tinted and labelled current change and incoming change, and a bar above the code steps through them one at a time: accept current, accept incoming or accept both. Accept all current and accept all incoming settle everything at once. Before, the only choice was the whole of your version or the whole of the one on disk.

### Nov 30

- Sound in exports and in playback starts exactly where the script puts it. Before, every sound at normal speed came about 21 ms early in exports and 43 ms early in playback.
- `captions()` reads every cue of an `.srt` file, including cues with spaces or a position such as `X1:…` after their times, or no spaces around `-->`. Before, those cues were silently left out.
- A written time with a minus in front counts back as a whole: `shift("-1:30")` moves a clip 90 seconds earlier. Before, only the minutes counted back, so `"-1:30"` meant 30 seconds earlier and `"-0:05"` meant 5 seconds later.
- When the Mac is so busy that reading a media file takes too long, an export or `origami frame` stops with "reading the media took too long while the Mac was busy, so frames could be wrong: try again" and leaves no file behind. Before, it could finish without a word with a cut starting a frame off.
- A timeline with more than 64 videos, pictures and titles is exported by Origami drawing each frame itself, so montages of hundreds of cuts or titles export. Before, they stalled or failed with "Resource temporarily unavailable". Such an export can take about twice as long as the old way did for the ones it managed.
- 4K, 1080p and 720p exports set the short side of the frame, so an upright 1080×1920 timeline exports at 1080×1920 at 1080p. Before, the size set the height, so it came out at 608×1080. Landscape exports are unchanged.
- Exports put every layer on the pixel the preview shows. Before, a title, shape or picture placed at an odd pixel could land one pixel up and to the left.
- Moving a one-key shortcut in Settings, such as Play from space to P, no longer stops the old key from typing in the code, the project name or a search.
- Dragging, shifting, splitting or deleting a clip on the timeline, or changing it in the Motion tab or by dragging in the picture, while unsaved lines have been added or removed above it, leaves the code alone and says cmd+s saves it first. Before, the edit landed on whichever line now sat where the clip had been and was saved at once, so deleting one clip could delete another.
- Opening another script closes the Export dialog. Before, pressing Enter in a dialog left open exported the new script into the old project's folder under the old project's name.
- Picking a font in the Motion tab after unsaved lines were added or removed above the text no longer crashes Origami or changes another text.
- A triple click on one of the last lines of the code while another program shortens the script no longer crashes Origami.
- Arrow, Tab and Delete keys no longer type their names into a `:` command or a `/` search. Before, `:2` and then the left arrow ran `:2left`.
- Leaving Settings › Keyboard while a shortcut waits for its new keys stops the waiting. Before, it kept waiting out of sight, the menu shortcuts did nothing, and the next key typed became that command's shortcut.
- Redo after the script changed on disk no longer writes the older version over the change. Before, cmd+shift+Z after an agent or another editor had changed the file put the undone text back over it.
- A coding agent can open only scripts that belong to your Mac account. Before, another account on the same Mac could have Origami open a script of its own that reads your files, then read them back through the agent tools.
- The Agent list in Settings keeps the last 8 callers, each name cut to 32 letters. Before, a program calling the agent address over and over with long names could fill Origami's memory.
- The agent address keeps answering after a burst of connections and holds at most 16 at once. Before, a program holding many connections open could stop it for good while Settings still said it was listening.
- A shortcut in the settings file that cannot be read leaves that command without a shortcut. Before, Origami crashed at every launch until the file was fixed.
- A code pane width or timeline height in the settings file below the smallest size you can drag to is brought back to that size. Before, Origami crashed on the first key typed.
- Stepping back frame by frame with many videos on screen no longer takes about a second per step, and no longer now and then leaves a video out of the picture.
- Playing layers that are moved, turned or blended takes a little less time per frame.

### Dec 1

- Clips can be placed in 3D, following After Effects' 3D layers. `depth` sets how far behind the picture plane a clip sits, `rotateX` tips it like a floor and `rotateY` swings it like a door. Clips with a depth are drawn by how far they are from the camera instead of in the order they are written, and where two cross each shows in front where it is nearer. A clip at depth 0 looks exactly as it did flat. See the new [3D](space.html) page.
- `camera({ lens, aperture, focus })` looks at the clips that have a depth, and moves and turns with `pos`, `depth` and the rotations. An `aperture` blurs what is nearer or farther than `focus`, more with distance, so a floor is sharp only where it crosses the focus distance. The aperture is in After Effects' pixels and blurs as much as After Effects does on a 1920 wide composition. `aim(x, y, depth)` keeps the camera pointed at a place, like a point of interest.
- `.centered()` makes `pos` place a clip's middle instead of its top-left corner, the way After Effects places a layer. The [3D](space.html#following-an-after-effects-tutorial) page shows how to carry a tutorial's numbers over.
- Playing or scrubbing a scene with clips in 3D keeps up with the clock: the preview draws smaller and with fewer blur samples while it moves, as small as it takes, and draws the full picture when it stops. A 1080p camera move with depth of field and motion blur played at about 1 picture a second and now keeps up at 30. Drawing clips in 3D also skips the empty parts of each clip, which takes about a third off the work of the frames measured in an export, with the same pictures.
- A new ease, `"smooth"`, moves through a key without stopping when the keys on both sides of it are smooth, so a camera can glide past several places in one motion. It is in the Graph tab's ease list too.
- `clip.follow(path, share)` puts a clip a share of the way along a path, wherever the path is put, and keys ride it along. A camera that follows a path looks where the path goes, so a line drawn with the pen and laid down as a floor becomes a road to fly along.
- A clip whose parent is a path that sits away from the middle of the frame now turns and scales about the middle of the path. Before, it used the middle of the frame.
- `clip.parent(other)` carries a clip along with another, and `empty()` makes a parent that draws nothing. The child moves with its parent, and turns and scales about the parent's point. Parents can have parents, which layers one move on another.
- `settings({ shutter: 180 })` adds motion blur to clips in 3D, from their own movement and the camera's.
- `path` takes a `width` to draw the line through its points instead of filling a shape, open or `closed`, with `dash` and `dashOffset`. `shown` on such a path draws only the first share of its length. `star(points, outer, inner)` draws a star.
- The pen tool writes an open line when you press Enter or double-click after two or more points. Before, it could only write a closed shape, after clicking the first point again.
- When a script has a clip in 3D, the Program header has a button that steps from the camera through a free view, top, front and side. These show the 3D clips with outlines and the camera as an orange wire frame, and the free view turns when dragged. `origami frame` takes `--view=top`, `front`, `side` or `free`.
- The Motion tab has a depth row on every clip, and rotate x and rotate y rows on clips in 3D. A camera has rows for its position, depth and rotation. `depth`, `rotateX` and `rotateY` can be followed like `pos` and `scale`.
- A clip in 3D shows its outline in the preview when selected, but cannot be dragged there yet.

## 0.1.0 (Nov 25, 2026)

### Nov 24

- The app now includes ffmpeg, so there is nothing to install before opening it: `brew install ffmpeg` is only needed to build Origami from source. It is FFmpeg 8.1.2 built with the dav1d AV1 decoder and no other outside library, which reads the same footage and sound as before. AV1 video plays and exports on every supported Mac, through the Mac's own AV1 hardware on an M3 or later chip and through dav1d on M1 and M2. Exports are H.264, HEVC and ProRes as before.
- HEIC, AVIF, JPEG XL and WebP pictures are now read by macOS itself, so they show in the preview and export. Before, every HEIC or AVIF picture failed to export with "Option loop not found", an iPhone photo previewed blank and was taken to be 512 pixels square, a JPEG XL picture never showed, and an animated WebP stalled an export for 30 seconds: it now shows its first frame. Wide-colour (Display P3) photos are converted to sRGB, so they look as they do in Preview. An `origami.lock` written by an earlier build is rebuilt the next time its script is opened, so pictures it had measured wrongly are measured again.
- A JPEG saved on its side with a rotation tag, as cameras and phones do for portrait photos, is shown upright at its upright size. Before, it was laid out with its width and height swapped. Other JPEGs are read exactly as before.
- A video, picture or sound file that cannot be decoded now gives an error on its script line that names the format and what to do, such as `image("logo.svg"): SVG pictures are not supported: export it as PNG first`, or says the file may be damaged. Before, the clip previewed blank with no message and only the export failed. The check decodes one frame the first time a file is used and again when the file changes.
- The docs have a [Supported formats](supported-formats.html) page listing the video, picture and sound files that work.
- Reopening a project shows its first picture sooner, by about 50 ms for a 1080p project on an M3, and no longer spends the next second or two running ffmpeg once for every clip. What ffmpeg says about each media file is kept in `~/Library/Caches/Origami/media.json` and used again while the file's size, dates and the installed ffmpeg are unchanged. Before, every launch asked again. The file is never in the project folder, lists the paths of media you have used, stays under about 4 MB and is safe to delete.

### Nov 23

- `origami frame` and `origami render` print the script's note, such as "line 3: lens 200 is lowered to 170, the most it takes", before they draw. Before, only `origami ir` and the app showed it. When a script has several such values the note is about the first one; before, it was about the last.
- A font name that is not installed, such as `text("Hi", { font: "NoSuchFontName" })`, now says it "is not a font installed on this Mac, or a font file next to the script". Before, it said the name "points to a file that does not exist", as if a file had been asked for.
- `curve` without its channel, as in `curve([[0, 0], [1, 1]])`, and `wheel` without its range now say which name goes first. Before, `curve` said it "takes points of two numbers", which the script had given, and `wheel` gave a JavaScript type error.
- A colour table (`.cube`) file that is empty, cut short or not a colour table at all, used with `look` or `inputLut`, now gives an error on its line as soon as the script is read. Before, the preview drew the clip without the look and said nothing, and only the export refused the file.
- An error for a misspelt or unknown name, such as `vidoe("x")`, names the line the name is on. Before, it named the line of an earlier clip, or no line. A loop that never ends names its line when the script has one loop, a mistake in the grammar reads `line 2: SyntaxError: …` like every other error, and two misspelt methods on one line name the one that failed instead of saying "not a callable function".
- A tip shown for a word in the code goes away when the pointer moves off the text, onto the empty space after a line, below the last line or up to the pane's header. Before, it stayed up and covered the next line.
- Marks set with `m` and a letter are cleared when another script is opened. Before, a mark from one project was still drawn on the next project's ruler.
- The New project dialog says "Type a name for the project" until the project has a name. Before, it said it would create `edit.js` straight in the chosen folder, which it never does.
- Asking to quit again while "An export is running. Quit and stop it?" is still open no longer puts a second copy of the question behind the first.
- When an export ends while the script has an error, the status bar says "exported …", or why the export failed, in front of the error, and shows the export's progress there too. Before, it showed only the error, so nothing told you the export had finished.
- `:history clear` asks "Remove all saved versions?" and removes them only on Remove, as the clear link in the History list does. Before, the command removed every version at once without a question.
- The `:help` panel fits the window: long lines wrap, and in a window too short for all of it the panel scrolls. Before, it was wider than the window, so the first and last words of every line were cut off.
- The timeline bar leaves out the buttons that do not fit when the left pane is narrow: first the timecode, then undo, redo, delete and the microphone, then the speed, T, ✎ and +. Before, in a small window or with the code pane dragged wide, the buttons were drawn on top of each other and the timecode ran over the code.
- A JPEG used with `image` now shows in the preview and as its timeline thumbnail. Before, most JPEGs drew nothing there, though they did appear in exports.
- A colour table (`.cube`) file edited or exported again while Origami is open now shows its new colours at once, in the preview and in exports. Before, a clip kept the table it was first drawn with until Origami was restarted.
- Exporting while the script has an error, from the Export dialog or with `:export`, first shows the error and asks whether to export the last version that worked. Before, it exported that older version without a word.
- Quitting during an export, and choosing Quit when asked, removes the hidden half-written file next to the output and the export's temporary folder before Origami closes. Before, both were often left behind, the file as large as the export had got. Stopping `origami render` with ctrl-C in a terminal now cleans up the same way; before, it left both too.
- `origami render --dry-run` and `:export --dry-run` no longer leave an empty folder in the Mac's temporary folder each time. Before, every dry run left one, and hundreds piled up. A folder is kept only when the printed command reads pictures of text or shapes from it, and the editor page now says where it is and that it is yours to delete.
- A sound, or a film's sound, that starts after a silence at the beginning of the timeline is exported with that silence, so the export's sound starts at 0 and lasts as long as its picture, and playing in the editor hears it at its place. Before, the export's sound track began where the first sound did, which some players and editors show out of step, and the editor played the sound straight away instead of at its time.
- Timeline thumbnails show a picture all along a film that has few keyframes, such as a screen recording or a clip encoded with one keyframe at its start. Before, every thumbnail after the film's last keyframe was blank, so such a clip showed only its first.
- Saving no longer hangs if another program swaps the script for a pipe at the very moment of the save; the save fails with its reason and your changes stay marked as unsaved.
- A solid colour with a fade, such as `color("#f00").for(2).fade(1)`, fades in the export as it does in the preview. Before, the export showed it at full strength from its first frame to its last.
- Text, a shape or an image with `speed`, such as `text("hi").for(2).speed(2)`, stays on screen for its whole length in the export, as in the preview. Before, the export showed it for its length divided by the speed, here 1 second, and then nothing.
- A film that is shorter than its clip, such as a 2 second film with `.for(5)`, holds its last frame to the end of the clip in the export, as in the preview. Before, the film vanished from the export two frames after it ran out.
- Playing, or exporting a range, from the middle of a sound's fade in starts at the loudness the fade has reached there. Before, the fade started again from silence.
- A colour table (`.cube`) file edited while Origami is open also shows its new colours on an image, shape or text that has a picture effect such as `blur`, and on text animated with `each`. Before, those two kept the old colours until something else about them changed.
- A function called through another name, such as `const r = rect` and then `r(1, 1, { radius: NaN })`, names the line of the call in its error. Before, the error said "line 0", or named the line of the call before it.
- A missing file that the script caught with `try` and moved past is no longer reported in place of a later mistake. Before, `try { video("nope") } catch {}` followed by a misspelt name reported the missing file.
- Brackets inside quoted text no longer count towards the limit of 100 nested brackets. Before, `text("((((…")` with more than 100 brackets was refused as nested too deep.
- Opening a clip in the Motion tab right after typing code that makes it follow another clip, before the script has been read again, no longer crashes Origami.
- Triple-clicking the line of a trimmed sound whose file cannot be read as sound opens its small player without the wave. Before, it crashed Origami.
- `:export --dry-run` says "could not write export.sh" when it could not, for example in a folder you may not write to. Before, it always said "wrote export.sh".
- A voice recording whose file can no longer be written, for example because the disk is full, stops by itself and the status bar says "recording stopped: could not write to voice/take-1.wav" and that what was recorded is kept as `voice_1`. The kept take holds exactly the sound that reached the file. Before, the recording went on counting time that was never saved, and the take added to the script could be an empty or damaged sound file.
- `lens` and `blur` keep to their limits when the value is a function of time. `.lens(t => 500)` is lowered to 170 and `.blur(t => 1e9)` to 16384, with the same note in the status bar as for a plain number, and a blur that moves past 16384, such as `.blur(t => 20000 + 1000 * t)`, is held there with the note "blur goes past 16384 and is held at 16384, the widest a picture can be". Before, these values went through as written, with no note.
- Brackets inside backtick text and inside comments no longer count towards the limit of 100 nested brackets. Before, a comment or a `` `…` `` text with more than 100 brackets was refused as nested too deep.
- Brackets nested thousands deep on a line that also has an apostrophe in backtick text, or a quote mark inside a pattern such as `/'/`, are refused with "brackets are nested more than 100 deep". Before, the script was reported as "script evaluation crashed".
- A function of time handed to a function called through another name, such as `const o = title.opacity` and then `o(t => NaN)`, names the line of that call in its error or note. Before, "a function of time must return a number" and "lens goes past 170" named no line there.

### Nov 22

- The New project dialog treats a link named `edit.js` in the chosen folder, even one leading nowhere, as a script that is already there, and never writes through it. Before, a link to a missing file made Origami create that file, wherever the link pointed, with the starter script. Recording a voice take likewise skips a take number whose file is a link, so a failed recording never deletes it.
- A script whose folder or file name holds a line break is left out of the recent projects list that Origami keeps between launches. Before, it came back as made-up entries, one of which could lead to a different script elsewhere on the Mac.
- A still image whose name holds a frame number pattern, such as `image("a%d.png")` or a folder called `100%d`, now shows that very file, at its own size, in the preview, the timeline and the export. Before, ffmpeg read it as a numbered sequence and showed a neighbour such as `a1.png`, or nothing. Names with a lone `%`, such as `50%.png`, and films and GIFs read as before.
- Exporting a badly damaged video no longer hangs. Its stream of decoding errors filled a pipe that Origami only read once ffmpeg had finished, so the export waited 30 seconds and failed, or never ended; it now ends at once with ffmpeg's own error, and a damaged video that ffmpeg can still read exports.
- The pictures an export writes for its text and shapes go into a new folder that only you can open, and are deleted when the export ends, also when ffmpeg cannot start, when its messages are not plain text, or when Origami is force quit. Before, those cases left them behind, up to a gigabyte for each very large layer.
- A text holding a control character, such as `text("ding\u0007")` or an escape character pasted from a terminal, is drawn without it: the character takes no room and draws nothing. Before, drawing such a text stopped with an internal error (a division by zero) instead of showing the frame.
- A hand-written clip object that marks a sound as something to draw now gives the error "is a sound, which has no picture to draw" on its line. Before, a sound with a huge width made the preview and exports work on a picture billions of pixels wide, which never finished.
- Starting Origami or the `origami` command-line tool with a file path that is not valid text, which a shell can pass, no longer crashes it at once; `origami` says the script is missing.
- The preview is drawn at most 8192 pixels on its long side, also with `preview: "full"`. A timeline larger than 8K, up to the 16384 allowed, is previewed at half size or less, so ten full-size layers on a 16384×16384 timeline take roughly a quarter of the memory (about 2.6 GB instead of about 10 GB, worked out from smaller sizes), where before opening such a project could make macOS close Origami. Timelines up to 8192 pixels wide and tall, which includes 4K and 8K, preview exactly as before, and exports are unchanged.
- Dragging an end of a very short sound or film in the timeline, such as a 20 ms click, trims it to the shortest length, 0.04 seconds. Before, it closed Origami.
- A hand-written clip object that ends before it starts now gives the error "has a time or speed out of range" on its line. Before, Origami could close as soon as it showed that clip in the code or the Motion tab.
- Opening a project shows its code at once, and while it takes longer than a tenth of a second to load, the picture says "loading edit.js" and then "drawing the first frame". Before, the code appeared a moment after the window, with nothing to say the project was still loading. Opening another project no longer leaves the previous project's clips on the timeline while the new one loads, where editing one would have written that change into the new script.
- Opening Origami with a script (`origami-app edit.js`) works out the script while the window is still being made, so the timeline is usually there in the window's first frame, and the first picture starts drawing as soon as the window is laid out instead of a moment later. On a busy test Mac the timeline showed about 80 ms sooner and the first picture about 30 to 70 ms sooner. The timeline and picture are unchanged.
- While a project loads, the timeline's thumbnails and waveforms wait until its first picture is shown, so they no longer slow that picture down. On a busy test Mac the first picture of a 1080p project with 12 cuts and picture effects appeared in about 0.93 s instead of 1.15 s at best. The thumbnails and waveforms follow right after and look the same.
- The window appears about a tenth sooner: the menu bar is now filled in just after the window is first drawn instead of before. On a busy test Mac the launch screen came up in about 107 ms instead of 118 ms at best. The menus and their keys are the same.
- A script that is there but cannot be read, such as one saved in an older text encoding instead of UTF-8, still opens with its error and an empty editor, but saving no longer writes that empty editor (or anything typed into it) over the script; the code stays marked as unsaved changes. Before, ⌘S erased the script.
- A matte made from a merged group, or from a clip that has its own matte, now cuts with that whole clip, with its scale, place, effects and own matte. Before, it used the clips inside the group as if the group were not there, or only the innermost matte.
- Groups and mattes nest up to 16 deep; one more gives the error "is inside itself or inside more than 16 groups and mattes" on its line. Before, about 150 nested groups took about 1.2 GB and 3 seconds for one 1080p frame, and a hand-written clip object could put a group inside itself, which closed Origami as soon as the frame was drawn. 16 nested groups take about 130 MB.
- A save that cannot be written, such as onto a full disk or a read-only drive, now keeps your changes on screen as unsaved and says why in the status bar, and Save when Origami asks about unsaved changes then stays open instead of closing and losing them. Before, the failure was silent. Saves are also written to a hidden file beside the script and moved into place, so a save cut short leaves the last saved script whole instead of half written; the file keeps its permissions and Finder tags. The same goes for `origami.lock` and Origami's own files.
- Origami › Check for Updates… says "Could not check for updates" when it cannot reach origami.video or gets an answer it cannot trust, instead of saying you have the newest version. When a version of Origami is no longer supported, it says so in an alert each time it opens, with Download and Later; it keeps working either way.
- A clip method Origami does not know, such as a misspelt `.tirm(0, 1)` or one from a newer version, is named in the error: "line 3: tirm is not a clip method: check the spelling, or the script may need a newer Origami". Before, it said "TypeError: not a callable function". A line with more than one unknown call still shows the old message.
- `:export name.mp4` onto a file that already exists asks Replace, Keep Both or Cancel, as the Export dialog does, instead of writing over it without a word, which could replace footage another script uses. `:export --dry-run` asks the same before replacing an `export.sh` in the project folder.
- Saving can no longer leave your script empty or cut short. Before, a save on a nearly full disk emptied the file first and then ran out of room, and Origami said nothing. Now the new text is written to a separate file and swapped in only once it is whole; if the save fails, the status bar says why until a save goes through, the code stays on screen marked unsaved, and Save on the unsaved-changes question waits instead of closing. A read-only script, which also failed silently, now says so the same way.
- `origami frame` refuses to write its still over a picture or video the script reads, as exports already did. Before, `origami frame edit.js 1 photo.png` replaced `photo.png` without asking.
- A huge `blur`, such as `.blur(1e9)` or a function of time that returns one, no longer freezes the preview and exports. A number over 16384 is lowered to 16384 and the status bar says so, and any blur wider than its picture is drawn as wide as the picture, which looks the same. Before, such a blur kept every core busy for hours and the frame never showed; it now takes well under a second.
- Picture effects (`roughen`, `blur`, `lens`, `displace`, `noise`, `fractal`, `levels`) now show on text animated letter by letter with `each` or `shown`. Before, they were silently left out of the preview and the export.
- A script Origami cannot read as text, such as one saved in another editor with a non-UTF-8 accent, one over 16 MB or a folder named `.js`, is no longer opened as an empty page. Before, the editor showed nothing and the next save replaced the whole file with what you had typed. Now Origami says why it was not opened and leaves the file as it was.
- Code you have typed but not saved now survives a force quit, a frozen Mac or a power cut. Before, it was kept only when Origami crashed or quit normally. Now a copy is kept in Origami's own folder each time the code changes, and the next open brings it back with the keep mine / use disk bar; the copy goes away once the code is saved or the changes are discarded.
- When another program changes the script while you have unsaved changes, its text is now kept in History as a version named "changed on disk". Before, choosing keep mine wrote over it with no way back.
- Opening a script that has a mistake or points to missing footage no longer keeps showing the script you had open before, and Export no longer writes that other script's film under the new one's name. The picture and timeline stay empty until the script works.
- `for` on a `stack`, a `cat` or a merged group now cuts the clips inside at its end, sound included, and the video ends there too. Before, a clip inside with its own length, such as a trimmed video, kept playing: a merged group went black but its sound and the timeline ran on, and a plain stack ignored the `for`. `loop` now repeats a whole stack, cat or merged group; before, it did nothing on them. `trim` on a stack or cat and `speed` on a merged group, which did nothing, now stop the script with an error on their line that says what to write instead.
- A video used as a matte is no longer heard, in the preview or the export. Before, its sound was mixed in unless you added `.mute()`.
- `at` and `shift` on a matte now move it from the start of its clip, so a matte can come in later than its clip. Before, they were ignored and the matte always started with its clip.
- Effect values outside what the effect can draw are brought inside its range, and the status bar says so, naming the line: `lens` past 170 either way, keys and functions of time included, `levels` with white at or below black, `noise` outside 0 to 1, a `fractal`, `roughen` or `displace` size or scale under 1, and a negative `roughen` border or sharpness. Before, they were used as written: `lens(180)`, a `roughen` or `displace` size of 0 and a `fractal` scale of 0 made the clip vanish or turn black, a negative sharpness hollowed a shape into a ragged frame, and `levels(0.6, 0.4)` was a hard cut with no warning.
- Autocomplete and the help shown when you hover a call now know `path`, `merge`, `matte`, `blend`, `fps`, `duotone` and the seven picture effects (`lens`, `blur`, `levels`, `noise`, `fractal`, `roughen`, `displace`), each with a one-line description. `merge` is offered only after a `stack` or `cat`, and the picture methods are not offered on a `sound`.
- Clicking `displace({ amount: 50 })` opens an amount slider from 0 to 100 pixels. Before, it ran from 0 to 1, like a colour amount, so any drag rewrote the amount to 1 or less, and the editor underlined amounts over 1 as out of range.
- Dragging a `path` in the preview now moves it, writing `.pos(x, y)` into the script as for other shapes, and its position can be changed in the Motion tab. Before, a path could be selected but a drag left the script as it was.
- A timeline that shows more videos at once than Origami kept decoders for (four on a Mac with 8 GB of memory, six on larger ones), such as a wall of 12 picture-in-picture videos, now keeps one decoder for each video on screen instead of starting ffmpeg again for every layer of every frame. A 4-second 1080p export with 12 videos, 14 titles and 14 moving shapes used about 179 seconds of processor time and now about 17. The pictures are unchanged.
- In footage with B-frames, which most cameras and phones record, Origami looks up where each clip's first frame is with a short ffmpeg run. An export now does this for every clip at once, on all cores, before it draws the first frame, and the preview does it in the background after each change, instead of one clip at a time as playback reaches it. Playing across a cut no longer pauses for it, and a montage of 300 cuts of 0.2 seconds waited about 30 seconds in total for these lookups during its export and now about 4 seconds at its start (measured while the Mac was busy with other work). The pictures are unchanged.
- While playing forwards and exporting, each video's next frame is now read from ffmpeg while the current frame is drawn, instead of only when it is needed. Measured while the Mac was otherwise fairly quiet, a 4-second 1080p export with 12 cuts, a picture-in-picture video, roughened images and a matte finishes about 15 to 20 percent sooner, and one with 13 videos on screen about 15 percent sooner; a montage of 300 short 640×360 cuts is unchanged. Each video being played holds one frame more, about 20 MB more at most in these exports. The pictures are unchanged.
- When Origami is force-quit or crashes during an export, the folder of temporary layer pictures that export was using is now removed along with the half-written file, instead of staying in the Mac's temporary folder. An export of 20 titles and 20 boxes over 720p video left 8.5 MB behind each time.
- A colour table (`.cube`) file used by `lut` or `look` is kept in memory once per version of the file only for the 32 most recently read, instead of every version and every file read since Origami opened. Each version of a 65-point table takes 3.3 MB, so re-exporting one from a grading app 50 times while Origami was open kept about 160 MB of old tables.
- Origami keeps at most the 16 fonts used last read in memory, instead of every font any title used since it opened. A font can take a lot of memory once read (Arial Unicode, which draws letters a title's own font lacks, such as Chinese or Japanese, about 360 MB; most fonts 1 to 15 MB), and playing 120 titles each in a different font held about 1.36 GB until Origami quit; now it stayed under about 520 MB.
- The timeline's clip thumbnails no longer pile up for as long as Origami is open. Every thumbnail ever shown, at every zoom level and trim, stayed in memory twice (about 70 KB in the app and 70 KB of graphics memory each, so 3,000 thumbnails come to about 400 MB). Now thumbnails not shown since the timeline last gathered 500 are let go, from both; a thumbnail on screen stays, and a sound's waveform is kept.
- Opening a script whose media Origami has not read before (no `origami.lock` yet, or new or changed files) reads each file once. Before, every clip after the first that used the same file read it again, one at a time: a montage of 300 cuts from 5 new files took about 14 seconds to open and now about 0.2 seconds, and 300 files each used twice took about 14 seconds and now about 3. The timeline and `origami.lock` are unchanged.
- A long script with more than about 10,000 names defined at its top level, as generated scripts can have, now evaluates instead of stopping with `RuntimeLimitError: reached the maximum stack size on this execution`, which named no line. A 50,000-line script with 10,000 named clips evaluates in about 4.6 seconds. Scripts that make their clips in a loop or an array, rather than naming each one, evaluate faster: 12,000 titles in about 1.4 seconds.

### Nov 21

- Picture effects (`roughen`, `blur`, `lens`, `displace`, `noise`, `fractal` and `levels`) on an image, shape or text, and on a video stepped to a lower rate with `fps`, are worked out once and kept while the picture and the effect's settings stay the same, instead of again on every frame. A 1080p export of 2 seconds with a roughened 1400×900 image in multiply over video took about 2.2 s and now takes about 0.7 s, and its memory peaked at about 58 MB and now at about 44 MB, because an image or shape whose effect never changes keeps only the finished picture. Playing such a timeline saves about 30 ms a frame for each roughened full-size image. A playing video's effect is still worked out for each new frame, so it holds no extra memory. The pictures are unchanged.
- `blur` on a picture that changes every frame, such as a video, is worked out on every core and in place: 2 seconds of blurred 1080p video export in about 1.8 s instead of 3.1 s, and a blurred 1080p frame takes about 30 MB less memory. The pictures are unchanged.
- An effect on a clip drawn less than a pixel wide, such as a video scaled down to almost nothing, no longer stops Origami; the clip is simply not drawn, as without the effect.
- `roughen` measures how far each pixel is from the picture's edge about four times faster. A roughened 1400×900 image is ready about 15 ms sooner the first time it shows, and 2 seconds of a roughened 1344×756 video over another export in about 1.3 s instead of 1.5 s. The pictures are unchanged.
- A `path` whose points move only for part of its clip no longer works out its outline again for every later frame on every frame drawn. A 60-second 320×180 export of a 16-point curved path animated over its first 2 seconds took about 5.5 s and now takes about 1.1 s. The pictures are unchanged.
- Groups, mattes and layers that are blended in multiply, moved, turned or stepped are drawn with less work: the clear pixels of a layer are skipped, a layer that sits on whole pixels reads one pixel of its picture instead of four, and a matte's mix and a group's colour pass use every core. A 2-second 1080p export of a group over video took about 0.95 s and now about 0.7 s, and of a video behind an alpha matte about 1.6 s and now about 1.2 s; an image in multiply over video uses about a quarter less processor time. With the changes above, a 4-second 1080p export with 12 cuts, a picture-in-picture video, three roughened images in multiply, two roughened moving shapes, a group and a matte took about 11.4 s and now takes about 4.5 s, using less than half the processor time, at the same peak memory. The pictures are unchanged.

### Nov 20

- With the search bar open, clicking in the code now sends your typing to the code. Before, it kept going into the search box. Click the bar or press ⌘F to type in the search again.
- Origami is now open source under the GNU General Public License, version 3: anyone may use, change and share it, and whoever shares it or a changed version shares the source under the same licence. Before, it was under the Functional Source License, which did not allow competing commercial use for two years.
- Origami's own text, in the code, the timeline and every panel, is now set in Paper Mono, which is built into the app. These docs use it too. Text in your videos is unchanged.
- While scrubbing, a `.LRF` proxy beside a clip is only used when it is a plain file. One that is something else, such as a named pipe, is skipped in favour of the clip itself; before, it could stall the preview for 20 seconds at a time.
- Reading media takes far less memory for huge pictures: a 1 MB, 16000×16000 PNG made each read of it take about 1 GB, and now takes about 6 MB, because ffprobe no longer decodes the picture just to learn its size. A project opened for the first time reads at most 8 new media files at once instead of 32. The sizes, lengths and kinds Origami learns from each file are unchanged.
- Playlist files are refused: `video`, `sound` or `image` on an HLS playlist (a `.m3u8` or `.m3u` file, or any file starting with `#EXTM3U`) or an ffmpeg concat list (a file starting with `ffconcat`) now gives the error "playlist files are not supported: use a video or sound file" on its line at once, even when `origami.lock` lists the file. The preview, thumbnails, waveforms and exports never hand such a file to ffmpeg either, and a `.LRF` proxy that is a playlist is skipped in favour of the clip itself. Before, a playlist that keeps waiting for its next part could stall them for 20 seconds or more each time.
- The timeline's thumbnails fill in about twice as fast for footage that has a small `.LRF` copy beside it, as DJI and GoPro cameras record: they are read from that copy, so they look the same at the same size. A copy that cannot be read, or that ends before the clip does, is skipped for the clip itself.
- Pressing play no longer freezes the window while Origami reads the media it is about to play. The play button changes at once and the playhead waits where it is until the sound is ready, so a file that takes long to read (up to 20 seconds for one that never answers) no longer stops typing, scrolling or pausing meanwhile.
- After a click in the code, backspace always removes the letter behind the caret. Before, the first backspace left a hidden one-letter selection, so the second one removed the letter in front; a pointer that slipped a pixel during the click did the same on the first. Dragging more than 3 pixels still selects.
- The caret in the search field sits right after the last letter instead of a gap away, and in front of the greyed "Search…" hint while the field is empty.
- A media file that never ends, such as a live HLS playlist (`.m3u8`) that keeps waiting for its next part, no longer freezes the preview, an export or the timeline's thumbnails until Origami restarts. An ffmpeg or ffprobe that sends nothing for 20 seconds is now stopped: the clip shows black where it could not be read, and a file the script is still reading gives an error on its line.
- A sound's waveform in the timeline covers at most the first day of the file, and is worked out without keeping the whole decoded sound in memory. Before, a tiny sound file with one sample a second could take gigabytes of Origami's memory.
- Exports use less memory: a 1080p export keeps only the video frames its layers need, so its peak memory fell from about 105 MB to about 65 MB (about 88 to 52 MB with two or three video layers). A 4K export with three or more overlapping video layers, one of them slowed down, no longer restarts a decoder for every repeated frame, so it finishes several times sooner (about 6 s instead of 35 to 60 s for a 4-second example).
- Stepping backwards one frame at a time no longer pauses about every second: while you step through the frames Origami has kept, it reads the ones before them in the background. Stepping back toward a cut also reads the end of the clip before it, so crossing the cut no longer waits about half a second. Stepping back 120 frames of 4K footage across two cuts took about 3.6 s with two to three pauses of about 0.3 s, and now takes about 1.3 s. Stepping back three frames at a time pauses about a third as long. Going back over the same few seconds again can find a few more frames to read, because the frames read ahead take up to a quarter of the preview's frame memory.
- A long timeline cut from a few media files uses less processor time while Origami sits idle: it checks each file for changes once per screen refresh instead of once per clip (with 451 clips from 34 files, about 0.05 ms of every 16 ms instead of 0.4 ms).

### Nov 19

- A timeline with more lanes than fit, such as 55 stacked layers, keeps every lane at least half its usual height instead of squeezing them into a few pixels each. Scrolling up or down then moves through the lanes, and cmd+scroll zooms; when every lane fits, scrolling zooms as before.
- **Scripts run in a helper process.** A script that runs for more than 30 seconds, or uses more than 2 GB of memory, is stopped and its error shows like any other, even when one call never returns (a runaway regular expression, a huge array). Before, such a script kept running in the background and could take all of the Mac's memory and close Origami. While a script is still reading new media files it gets more time, up to 5 minutes.
- A script whose timeline is over 16 MB as text (tens of thousands of clips, or one huge value), or that animates more than 1,048,576 values, is stopped with an error. Before, reading such a timeline back could take several gigabytes of Origami's own memory.
- A captions file with more than 262,144 lines is refused with an error naming the line. Before, a file of many blank lines kept the script busy until it was stopped after 30 seconds.
- Long captions files load several times faster: a day-long .srt with 30,000 captions took about 20 seconds on every run, and now takes about 6.
- Reading back a script's timeline takes far less of Origami's memory: a timeline with millions of animated numbers and one bad clip took about 900 MB, and now takes under 50 MB. The bad clip's error now always names its own line, even when a clip before it changes over time.
- If Origami is updated or moved while it is open, a script that needs a fresh helper now says "Origami was updated: restart it to run scripts" instead of running with the new version's helper.
- The update notice only shows a version made of numbers and dots, and only links to a plain address on origami.video.
- A force-quit or crash during an export no longer leaves a hidden half-written file beside the destination.
- A project can no longer run the Mac out of memory by naming one font or colour table through many spellings of its path (`./a.ttf`, `././a.ttf`, …): each file is read and kept once.
- An export at a size larger than the timeline that would draw a clip over 16384 pixels on a side, such as very large text on a small timeline exported at 4K, now stops with an error naming the clip's line instead of crashing Origami.
- Recovered unsaved code and remembered export choices are only offered for the exact script they were kept for, never for another script that happens to share their file name in Origami's folder. Export choices and unsaved code kept by earlier builds are not offered again.
- Saved versions written while quitting are flushed to disk before Origami exits.
- The code pane shows at most 500 warnings at a time, plus the script's error. A line of tens of thousands of brackets no longer freezes Origami for seconds on opening and after every keystroke, and the Graph tab no longer freezes on a script of about a thousand clips that follow one another. Autocomplete, search and folding also stay quick on scripts with tens of thousands of names, matches or brackets.
- A line of hundreds of thousands of characters no longer slows the code pane or fills the Mac's memory: its error squiggle, search highlights and colours are only drawn for the part on screen. Scrolled more than about 4,000 characters into such a line, colouring starts 4,096 characters before the visible part, so a string that began further left can show in code colours.
- The Graph tab, the follow menu and "go to source" stay quick on scripts of many thousands of clips: with 20,000 clips each took over 2 seconds, and now takes a fraction of a second.
- The first picture after opening a script with DJI footage shows about a quarter sooner (about 0.12 s instead of 0.16 s): Origami now reads the full-size file and its `.LRF` at the same time, and reads the `.LRF` twice as fast.
- Scrubbing DJI footage is smoother: while dragging slowly each picture takes about a sixth less time, and a fast drag that jumps more than 20 frames now starts reading the `.LRF` at the new spot instead of reading through every frame in between, so the picture updates about a quarter more often.
- Zooming a clip without turning it uses about a fifth less processor time per frame, and such exports finish a little sooner.
- Stepping backwards through 4K footage pauses about half as long (about 0.23 s instead of 0.45 s) each time Origami has to read the frames before the ones it has kept: it now starts reading them while you are still stepping through the kept ones.
- When macOS stops one of the ffmpeg processes the preview reads video from, for example because memory is short, the preview starts a new one straight away instead of showing that clip black for up to a second.
- A media file Origami could not read once, for example while it was still being copied or while the Mac was short of memory, is read again after a few seconds of playback instead of staying misread until it changes or Origami restarts.

### Nov 15

- **History.** Every save keeps a version of the script on your Mac. The ↺ button in the code pane, cmd+y, File › History… or `:history` lists them by day with what changed; click one to compare it with the code on screen and restore it as a new save, which cmd+z undoes. Versions stay in `~/Library/Application Support/Origami/history`, never in the project folder: everything from the last week, then one an hour for a month and one a day for a year, up to about 50 MB per script.
- **Export dialog.** ⇧⌘E opens a dialog to pick where to save, the resolution (timeline, 4K, 1080p, 720p), the format (H.264, HEVC or ProRes 422), the quality, the range (whole timeline or the selected clip) and whether to include audio. It shows the file size it expects, asks before writing over an existing file (Replace or Keep Both), and remembers your choices for each project. 4K keeps text and name tags sharp.
- **Usage and crash reports, only if you say yes.** The launch screen asks once whether to send anonymous usage and crash reports. Nothing is sent before a yes, and Origami › Share Usage and Crash Reports or `ORIGAMI_NO_TELEMETRY=1` turns it off. The [Privacy](privacy.html) page lists exactly what is sent.
- **Type tool.** Click T beside the speed (or press `t`), then click the preview to add text at that spot and at the playhead.
- **Edit text on the picture.** Double-click a text in the preview to retype it there: Enter saves, Esc cancels, Shift+Enter starts a new line. The T tool now types straight onto the picture.
- **Font picker.** A font row in the click controls and the Motion tab opens a searchable list of the project's fonts and every font on this Mac. It works when the script names the font with a variable.
- **Clear history.** `clear` at the bottom of the History list, then `remove`, deletes every saved version of the script; `:history clear` does the same.
- A failed or cancelled export no longer damages a file that was already at the destination: Origami writes beside it and swaps the new file in only when the export finishes.
- The app now carries the licence texts of the open-source code it is built with (`THIRD-PARTY-LICENSES.txt`).
- Quitting from the Dock or logging out with unsaved changes saves them in `~/Library/Application Support/Origami/recovered` and offers them back the next time you open the script.
- If ffmpeg is missing, Origami says so and how to install it: `brew install ffmpeg`, then reopen Origami.
- The Open Recent list moved to `~/Library/Application Support/Origami`; your old list is carried over.
- **Safer to open other people's projects.** A project can no longer make Origami write outside its folder through a planted link, make ffmpeg open a web address, or preset a web address as the export destination. Devices, pipes and oversized scripts, caption, LUT and font files are refused instead of freezing the app. An export no longer writes through a link or stalls on a pipe planted at the destination, a remembered export size or quality the dialog does not offer is ignored, a project can no longer show its own "recovered" code in place of the script, and export settings are kept on your Mac instead of in the project folder. Crash reports carry only the source location and standard error messages. The update notice only links to Origami's own GitHub page.
- 4K, 1080p and 720p exports of a very wide or tall timeline stop at 16384 pixels on the long side instead of running the Mac out of memory.
- Quitting never hangs on saving history: when another window or program is writing the same script's history, Origami waits at most a quarter of a second.
- The crash log moves to `~/Library/Logs/Origami/origami.log.old` once it passes 4 MB, and Origami reads at most its newest megabyte when it opens.
- Colour grades preview and export faster: applying a grade to a frame takes about half the time, so grade sliders respond sooner.
- Exports with text, motion or grades finish about a fifth sooner.
- Undo history uses far less memory: each step keeps only the lines that changed.
- Typing in very long scripts is up to three times faster.
- Colour backgrounds, see-through overlays, pictures with transparency and fades draw about two and a half times faster in the preview and in exports: blending now uses every core.
- Big shapes and vignettes appear sooner: a large rounded rectangle or a vignette is drawn in under half the time, so dragging their sliders responds faster.
- Playing graded footage takes about a tenth less time per frame and holds about 100 MB less memory, because the preview reuses its frame memory instead of asking for new memory every frame. Exports finish 5 to 15% sooner for the same reason.
- Crossing a cut while playing or scrubbing no longer waits about 10 ms for the previous clip's decoder to close.
- The first press of play after opening a project no longer freezes the window while Origami reads each media file one after another (about 0.2 s on a 10-file project): the files are now read in parallel in the background as soon as the script loads, and exports start about 0.15 s sooner.
- Fixed a rare freeze where the preview, thumbnails or an export could wait forever on an ffmpeg that had already finished.
- **Menu bar.** Origami, File, Edit, View, Window and Help menus, with every existing shortcut on its item. New: ⌘N new file, ⌘O open, ⇧⌘E export, ⌘W close, ⌘M minimize, ⌘H hide.
- **Open….** A button on the launch screen and ⌘O open any script, and double-clicking a `.js` file in Finder (or Open With › Origami) opens it. Opening another script or quitting asks before losing unsaved changes, and quitting asks before stopping a running export.
- The launch screen shows the app's version and tells you when a newer one is available.
- Opening a project for the first time is about three times faster: media files are read in parallel.
- If the app crashes with unsaved changes, they are saved in `~/Library/Application Support/Origami/recovered` and offered back the next time you open the script.
- Works when opened from Finder or the Dock: ffmpeg is found in Homebrew's folders too.
- After jumping to a new spot, the full-quality picture arrives about 100 ms sooner.
- The app shows its first frame about three times sooner and uses about 400 MB less memory when a project has text.
- Colour-grade drags are up to a fifth faster, and graded playback does less work per frame.
- Dragging the edges of a named clip on the timeline works again.
- Letting go of the playhead after resting during a scrub shows the full-quality picture almost at once (about 30 ms instead of 260 ms).
- A cut or delete that brings another 4K clip under the playhead shows it about a third sooner.
- Moved, scaled or rotated layers draw up to a quarter faster.
- Every edit, drag and slider updates the picture sooner: the script runs in about half the time.
- Projects with many keyframes respond faster: every edit, drag, slider, undo and save on a project with long keyframed labels updates the picture in about half the time, and the cost no longer climbs with the number of keys.
- Big projects respond faster again: an edit, drag, slider, undo or save on a project with many keyframes updates the picture in about a third less time, and a script with hundreds of keyframed labels runs three to four times faster.
- Labels that follow another clip's position or opacity no longer slow the project down as the leader gains keyframes.
- On Macs with 8 GB of memory Origami keeps about 0.4 GB less in memory after scrubbing.
- Scrolling a very long script is smoother.
- **Exports about twice as fast**, using the Mac's built-in video encoder at the same picture quality. Files are larger, about twice the size of before. Frames wider or taller than 4096 pixels are saved as HEVC.
- Jumping far in 10-bit HEVC footage (such as DJI's) and opening a project are about 50 ms faster.
- The Motion tab draws more than twice as fast on big projects.
- Jumping onto a keyframe in footage without B-frames (such as DJI's) no longer decodes the whole second before it: the slowest far jumps are about a fifth faster.
- **Preview matches export on more kinds of footage:**
  - Jumping to a frame just before a keyframe in footage with B-frames shows that frame instead of a neighbour.
  - Variable-frame-rate footage (phone recordings) shows the same frame in the preview as in the export.
  - MPEG-TS footage (`.ts`, `.MTS`, `.M2TS`, `.vob`) shows the same frame in the preview as in the export, played or scrubbed.
  - A trimmed MPEG-TS or MPEG-PS clip (`.ts`, `.MTS`, `.vob`, `.mpg`) starts on the frame at the trim point, in the preview and in the export, instead of on the next keyframe. Its sound stays in step and it plays to the last frame of the file.
  - A clip that starts exactly half-way between two timeline frames no longer moves by a frame when an edit before it shifts its start by a rounding error.
- Fixed memory that kept growing while dragging colours, shapes or text, and during long exports with captions.
- **Fixed crashes and hangs:** clicking a clip right after deleting lines, a script that never finishes, very deep nesting, two exports at once, and clips placed off the frame or with a negative size.
- **Fixed script damage:** recording a take or pasting after a line ending in a comment or `;`, and dragging the edge of a clip whose `.trim(` spans several lines (now refused with a note).
- **Fixed wrong output:** very slow or very fast clips with sound, fades longer than the clip, empty text, rotated phone video, and accented letters in the default font.
- **Clearer errors:** most errors now point at the right line, corrupt or non-media files are reported instead of accepted, and export failures say what failed.
- `settings` called as `globalThis.settings(...)` or under another name reports its real line instead of "line 0".
- NaN, Infinity or text where a number belongs (`scale(NaN)`, `pos(Infinity, NaN)`, `wheel("shadows", { hue: "3" })`, curve points, a `rect` radius, a `line` width, `keys`, `delay`, `bezier`) is refused with a message that names the line and what takes the number.
- Names every JavaScript object carries (`valueOf`, `toString`, `constructor`, `__proto__`, …) are no longer taken for clip methods, eases, `each` modes or settings: `text("a").valueOf()` fails like any unknown method instead of making the clip vanish, and a clip used as text, as in `` text(`${title}`) ``, says "a clip cannot be used as text or a number" on its line. `video`, `sound`, `image`, `captions` and `text(…, { font })` called under another name, and Origami's internal `__` functions called from a script, report a plain message on the right line instead of a JSON position or "line 0"; an error quoting a very long name appears at once instead of after up to 30 seconds; and `settings({ fps: undefined })` keeps the frame rate instead of failing.
- **Fixed from the second round of testing:**
  - Changing preview quality from the ⋯ menu no longer crashes or breaks scripts. It edits your `settings(...)` call in place, keeping its layout.
  - A drag let go outside the window ends there.
  - The last frame of a clip holds instead of flashing black, and preview and export show the same frame at every time.
  - Splitting keeps the frame at the playhead and leaves every other frame as it was, including DJI footage at 29.97 fps on a 30 fps timeline, and is instant again.
  - Splits write times to the millisecond, with more decimals only when a frame needs them, and keep every frame in preview and export at any frame rate, including 24 fps.
  - Splitting a clip in `cat( )` no longer moves the clip after it by a frame, and splitting 24 fps footage on a 25 or 30 fps timeline no longer changes a frame beside the cut in the export. When the frame at the playhead cannot be cut exactly, the split lands on the nearest frame that can and a note says where.
  - A take or paste after a muted group no longer goes inside it.
  - Replacing a media file under the same name shows the new footage.
  - Autocomplete always fits in the window.
  - Times like 1:59.99 no longer show as 1:60.
  - The copied timecode lands on the frame shown.
  - In full-screen preview, keys no longer edit the hidden script.
- **Fixed from the third round of testing:**
  - Exporting onto a file your script uses is refused, however the name is spelled. Before, a different letter case or a symlink let it overwrite your footage.
  - A huge size or scale is an error on its line instead of crashing the app.
  - A take or paste no longer lands in the wrong group when a comment contains an apostrophe.
  - An `ffmpeg` that can't run, early on your PATH, no longer hides a working one.
  - Colours are hex only, such as `"#ffffff"`. Anything else is an error on its line instead of black. Click a colour in the script to pick it on the colour wheel.
  - Odd frame sizes are rounded up to even numbers, because video files need even sizes, and the status bar says so.
  - An export that stops making progress for 30 seconds is stopped and reported. Exports stop when the app quits. A second export waits for the first.
  - An export stops even when Origami is force-quit or runs out of memory, instead of running on in the background.

### Nov 14

- **Sharper preview.** The preview is drawn at the size your screen shows it, so small text looks the way it will in the export. `settings({ preview: "auto" | "full" | "half" | "quarter" })` or the ⋯ menu changes it.
- **Faster scrubbing on DJI footage.** While you drag the playhead, frames come from the camera's `.LRF` file, then the full frame replaces it when you let go. `settings({ proxy: false })` turns this off.
- **Frame-accurate preview.** Jumping, stepping and playing show the same frame, and it matches the export.
- **Voiceover.** The red dot in the timeline bar records from the playhead into `voice/take-N.wav` and adds the take to your script.
- **Full-screen preview.** The corner icon above the preview, or `f`, fills the window with the picture.
- **Clip menu.** Right-click a clip on the timeline to split, cut, copy, paste, duplicate or delete it, or use S, ⌘X, ⌘C, ⌘V, ⌘D and ⌫.
- Double-click empty timeline space to move the playhead there.
- Click the time in the timeline bar to copy it in seconds, ready to paste into a parameter.
- A muted sound no longer takes up a lane or stretches the timeline.
- The timeline scrolls and zooms in keyboard mode too.
- Autocomplete never covers the line you are typing.
- Dragging sliders, keys and clips is about twice as fast on large projects, and pasting long text is up to 200 times faster.
- Secondary colour correction takes `exposure`.

### Nov 13

- **Motion tab.** Every animated property of the selected clip as a row with its keys on a ruler, a Graph Editor for curves, and drag-to-connect between properties.
- **Graph tab.** A picture of which properties follow which.
- **Connections.** One clip's property can follow another's: `tag.pos(title.pos)`, with `add` and `mul` for offsets.
- **Shapes.** `rect` and `line`, text with a `background` plate and `align`, and colours with transparency.
- Drag a clip in the preview to place it; with keys, the drag sets the key at the playhead.
- Colour curves are edited by dragging points on the pad.

### Nov 12

- First version: the script language, preview, export, and the editor with timeline, colour tools, search, folding, autocomplete and hover help.
- Animated values with `keys(...)`, eases, typewriter text with `.shown` and per-letter animation with `.each`.
