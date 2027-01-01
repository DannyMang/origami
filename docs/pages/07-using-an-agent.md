# Agents

A coding agent such as Claude Code can edit your video with you. The agent changes the script file, and Origami reloads it as it does for any other editor. While Origami is open it also answers the agent's questions: what the script language can do, which project is open, where the playhead is, which clip is selected, whether the script has an error, and what a moment of the video looks like.

## Connect

Open Origami, then run the line for your agent once in a terminal.

Claude Code:

```sh
claude mcp add --scope user --transport http origami http://127.0.0.1:47600/mcp
```

Help › Copy Agent Setup Command copies this line. `--scope user` makes Origami available in every folder. In Origami 0.4.0 and earlier the copied line lacks it and connects only the folder you run it in, so add it yourself.

Codex:

```sh
codex mcp add origami --url http://127.0.0.1:47600/mcp
```

Any agent that speaks MCP over HTTP can use the same address. It answers only while Origami is open.

## Without the app

An agent can also read one script while Origami is closed. Claude Code starts the server itself; give it the full path of your script:

```sh
claude mcp add origami-script -- /Applications/Origami.app/Contents/MacOS/origami mcp ~/Movies/trip/edit.js
```

It answers `get_guide`, `get_project`, `get_timeline`, `get_frame` and `get_comments` for that script. There is no playhead or selected clip, and it cannot answer a comment.

## Change the port

When another program already uses the port, Help › Copy Agent Setup Command says "no agent can connect" and copies nothing.

1. Pick another port in Settings, under Agent.
2. Quit Origami and open it again.
3. In Claude Code's case, remove the old address with `claude mcp remove --scope user origami`. If you added it without `--scope user`, run `claude mcp remove origami` in the folder where you added it.
4. Run the line above again with the new port.

## What the agent can ask

| Tool | Answer |
| --- | --- |
| `get_guide` | How to work in Origami and every function and method, or one of these pages in full: Basics, Video, Arranging, Methods, Color, Motion, 3D, Supported formats, Editor, Shortcuts and settings |
| `list_projects` | The project in the front window and the ones opened recently |
| `open_project` | Opens a script in the front window, or brings forward the window that already has it. Origami asks you first when you have unsaved changes. Your account must own the script, and no other account on this Mac may be able to change it. A script on a network share, or on a drive that ignores who owns files, is refused |
| `get_project` | Script path, frame rate, size, duration, playhead, selected clip, the script error and warnings |
| `get_timeline` | Every clip with its times and the script line it comes from |
| `get_frame` | A picture of the video at the playhead or at a time the agent names. A 1080p or 4K video comes 960 pixels wide |
| `get_comments` | Your [comments](editor.html#comments) with their times, spots, words and the clips on screen then, and each open one's frame with the spot ringed |
| `resolve_comment` | Marks a comment answered, with a few words on what changed. Only you verify it |
| `get_comment_frames` | A comment's frame in the export it was written on and the frame now, with the lines that changed |
| `get_rounds` | Each export's comments with their state and the lines that changed since |

- With several windows open, the project in the front window answers.
- "This clip" and "here" work: the agent sees the selected clip and the playhead.
- None of these tools changes your script. Through them the agent can only open a project and answer a comment. It edits the file with its own tools, so its changes arrive like a save from any other editor, and undo steps back over them.
- If you have unsaved changes in the code when the agent saves, Origami merges the two. Where you both changed the same lines it shows both and asks which to keep: see [Edit in another program](editor.html#edit-in-another-program).

## Start a project

No tool creates a project. The agent makes a folder with an `edit.js` in it, using its own file tools, then calls `open_project` with the path of that file.

## Export

No tool exports. Export in the app with cmd+shift+e, or have the agent run the [command line](basics.html#command-line):

```sh
/Applications/Origami.app/Contents/MacOS/origami render edit.js out.mp4
```

A name ending in `.m4a` or `.wav` exports [only the sound](editor.html#export-only-the-sound).

## Comments

Pin [comments](editor.html#comments) on the picture, then ask the agent to "do the comments". For each one it gets the frame with the spot ringed, the spot's x and y in the units of `.pos()`, and the script lines of the clips on screen. After making a change and looking at the frame, it answers the comment with a few words, shown beside it in Origami. The comment stays open until you verify it yourself.

## Privacy

The address is on your Mac only and is not reachable from the network. Requests sent by a web page are refused. There is no password: any program on this Mac can use the address while Origami is open, including programs run by other accounts.

Whatever the agent reads through it goes wherever that agent sends what it reads: file paths, clip names and times, your recent projects, your comments and pictures of your video. The same goes for the script, which the agent reads from the file.
