# Agents

A coding agent such as Claude Code can edit your video with you. While Origami is open it answers the agent's questions on your own Mac: what the script language can do, which project is open, where the playhead is, which clip is selected, whether the script has an error, and what a moment of the video looks like. The agent changes the video by editing the script file, and Origami reloads it as it does for any other editor.

## Connect

Help › Copy Agent Setup Command copies this line. Run it once in a terminal:

```sh
claude mcp add --transport http origami http://127.0.0.1:47600/mcp
```

Any agent that speaks MCP over HTTP can use the same address. Origami has to be open: the address answers only while it is. When another program already uses the port, such as a second Origami, the menu item says "no agent can connect" instead of copying the line: pick another port in Settings, under Agent, and open Origami again.

## What the agent can ask

| Tool | Answer |
| --- | --- |
| `get_guide` | How to work in Origami and every function and method, or one of these pages in full |
| `list_projects` | The open project and the ones opened recently |
| `open_project` | Opens a script in Origami that your account owns and no other account on this Mac can change, not one on a network share or a drive that ignores who owns files. Origami asks you first when you have unsaved changes |
| `get_project` | Script path, frame rate, size, duration, playhead, selected clip, the script error and warnings |
| `get_timeline` | Every clip with its times and the script line it comes from |
| `get_frame` | A picture of the video at the playhead or at a time it names, at most about 960 pixels wide |
| `get_comments` | Your [comments](editor.html#comments) with their times, spots, words and the clips on screen then, and each open one's frame with the spot ringed |
| `resolve_comment` | Checks a comment off once the agent has made the change |

- "This clip" and "here" work: the agent sees the selected clip and the playhead.
- Nothing here changes your script; checking off a comment is the only thing the agent can change in Origami. The agent edits the file with its own tools, so its changes arrive like a save from any other editor, and undo steps back over them.
- If you have unsaved changes in the code when the agent saves, Origami merges the two. Where you both changed the same lines it shows both and asks which to keep: see [Editor](editor.html).

## Comments

Pin [comments](editor.html#comments) on the picture, then ask the agent to "do the comments". It reads each one with the frame it is on, the spot ringed, and the script lines of the clips on screen there; its x and y are in the same units as `.pos()`. After making a change and looking at the frame, it checks the comment off and the tick shows in Origami.

## Privacy

The address is on your Mac only and is not reachable from the network. Requests sent by a web page are refused. Whatever the agent reads through it, your script, file paths and pictures of your video, goes wherever that agent sends what it reads.
