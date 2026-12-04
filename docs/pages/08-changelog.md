# Changelog

What changed in each version of Origami. The launch screen shows the version you are running under the name, and clicking it opens that version's release on GitHub; when a newer one is out, that line turns blue and underlined, and clicking it opens the download page.

## Unreleased

### Dec 3

- Split, cut, copy, duplicate, move and trim work on a clip that shares its line with others, such as a file dropped into a `stack` written on one line. Before, only delete did, and the rest said the line holds more than the clip.
- Split also cuts text, pictures, colours and shapes in two at the playhead.
- The timeline scrolls a little past its end.
- Clicking a clip on the timeline scrolls the code to that clip's own call and outlines it, even far along a long line.
- Sliders name what each number means: `fade` shows in and out (in & out for one number), `trim` from and to, `pos` x and y, and a one-number call such as `exposure` its own name, instead of 0 and 1.

### Dec 2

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
- **Usage and crash reports, only if you say yes.** The launch screen asks once whether to send anonymous usage and crash reports. Nothing is sent before a yes, and Origami › Share Usage and Crash Reports or `ORIGAMI_NO_TELEMETRY=1` turns it off. The Privacy section of the introduction lists exactly what is sent.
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
