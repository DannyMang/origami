# Working in Origami

Origami is a video editor where the whole edit is one JavaScript file. The app shows a preview, a timeline and the code, and all three are views of that file.

## How to work

1. Call `get_project`. It gives the script path, the playhead, the selected clip and any error.
2. Read the script with your own file tools.
3. Edit the script with your own file tools and save it. Origami reloads it at once. There is no tool that edits: the file is the edit.
4. Call `get_project` again. If `error` is set, fix that line before anything else. `issues` are warnings on single lines.
5. Call `get_frame` at the times you changed and look at the picture before you say you are done.

## Comments

The user can pin comments to a spot in the picture at a moment of the video. `get_project` counts the ones neither answered nor verified. When it is above 0, or the user says "the comments", call `get_comments`: each comment has its words, its time, its spot as x and y in the units of `.pos()`, and the clips on screen then with their script lines, and each one not verified comes with its frame, the spot ringed. A comment follows the clip it was written on: that clip is first in its list, marked anchored, with the line and column of the call that made it. Make the change, look at the frame with `get_frame`, then call `resolve_comment` with its id and a few words on what you changed: the user reads them beside the comment. You cannot verify a comment; only the user does, in Origami. `get_comment_frames` shows a comment's frame in the export it was written on beside the frame now, and `get_rounds` lists every export's comments with their state.

## Rules

- The last expression in the script is the video.
- Times are seconds, or a "m:ss" string.
- Paths are relative to the script.
- Make the smallest change that does what was asked, and keep the way the script is already written.
- When the user says "this clip" or "here", they mean `selected` and `playhead` from `get_project`.
- If `unsaved` is true, the user has changes in Origami that are not in the file yet. You can still save the file: Origami merges your changes into theirs and asks them about any line you both changed.
- If `conflicts` is above 0, the user is still choosing between their lines and yours. Do not write to the file again until it is 0, and read the file again before your next edit.
- `get_timeline` lists every clip with the script line it comes from and how long its source file is.
- Use only the functions and methods listed below. For details and examples call `get_guide` with one of these topics: basics, video, arranging, methods, color, motion, 3d, formats, editor, shortcuts.

## Every function and method

