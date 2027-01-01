# Basics

A script is a JavaScript file that describes one video. This page covers times, file paths, the video's size and frame rate, the limits on a script, and the command line.

## Script

Plain JavaScript. The last expression is the video, and a clip on a line of its own before it is not shown: put clips together with `stack` or `cat`.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  text("hello"),
)
```

To use footage, put the file in the project folder and write `video("holiday.mp4")`, or drag it from Finder onto the timeline. The examples in these pages use files such as `clips/surf.mp4`: put the path of a file you have in its place. The project folder is the one that holds the script. New projects are in `~/Movies/Origami` unless you picked another place.

Press cmd+s to see a change you typed: the picture and the timeline follow the script when it is saved.

A script is one file. There is no `import`, `require` or `console.log`. When a script fails, the status bar shows the error and its line.

## Time

Write a time in seconds, or as a "m:ss" string. `"0:05.5"` and `"1:02:03"`, with hours, work too. A time can be up to 24 hours.

```origami
const clip = video("clips/waterfall.mp4")
cat(
  clip.trim(1, 3),
  clip.trim("0:05", "0:07"),
)
```

## Folders

Paths are relative to the script. You can build them with variables. The extension is optional, except in [`model`](space.html#model): a model's file often shares its name with others, like the `.bin` beside a `.gltf` or the `.mtl` beside an `.obj`.

```origami
let folder = "clips"
let file_1 = video(folder + "/surf")
file_1.trim(0, 2)
```

## settings

Sets the frame rate and size of the video.

```origami
settings({ fps: 24, size: [480, 270] })
video("clips/surf.mp4").trim(0, 2)
```

| Key | Values | Default |
|---|---|---|
| `fps` | a whole number from 1 to 240 | 30 |
| `size` | `[width, height]` in pixels, each from 1 to 16384. Video files need even sizes, so an odd number is rounded up and the status bar says so | the size of the first video in the script, or 1920 by 1080 when there is none. When a change made in the app, such as adding a video beside a title or deleting the first video, would give a project with clips in it another size, Origami writes the size it had into `settings` |
| `shutter` | the shutter angle of [motion blur](space.html#motion-blur) for clips in 3D, from 0 to 720 degrees | `0`, which is off |
| `preview` | `"auto"`, `"full"`, `"half"`, `"quarter"` | `"auto"`: as sharp as the screen shows it, at most 1920 wide while playing |
| `proxy` | `true`, `false` | `true`: while scrubbing, DJI clips show their low-resolution `.LRF` file, then the full frame when you let go |

`preview` and `proxy` change only the preview, never the export. The preview row in the ⋯ menu of the timeline bar writes `preview` for you.

The preview is never drawn more than 8192 pixels on its long side, also with `"full"`. A bigger timeline is previewed smaller and exports at its full size.

## Limits

Going over one of these stops the script with an error.

| What | Limit |
|---|---|
| Time running the script's own code | 10 seconds |
| Time in all, with working out every animated value | about 30 seconds |
| Time while new media files are still being read | 5 minutes |
| Memory | 2 GB |
| Loop passes in one function | 100 million |
| Clips | 100,000 |
| Frames one animated value runs over | 10 million |
| Animated values | 1,048,576 |
| The timeline as text | 16 MB |
| Brackets inside brackets | 100 deep. Brackets in quoted text, backtick text and comments do not count |
| `cat` and `stack` inside each other | about 125 deep |
| Size of a drawn clip | 16384 pixels on a side, and 64 million pixels in all or the size of the frame if that is more |
| Points in a path | 10,000 |
| Characters in a text or a clip name | 10,000. Split a longer text into several clips |

- **Loops.** All the loops written directly in one function, or directly at the top of the script, share one count, loops inside loops included. A loop of 12,000 passes inside another of 12,000 is over it. A function called from a loop starts its own count on every call, so moving the inner loop into a function avoids the limit.
- **Endless scripts.** A loop over the limit stops with "a loop ran more than 100 million times, so the script was stopped: check that it can end". A function that calls itself without end stops with "a function called itself too many times, so the script was stopped: check that it can end".
- **Nested `cat` and `stack`.** `reel = cat(reel, clip)` in a long loop nests one level per pass. Put the clips in a list and pass it to one `cat` instead. The error names the line where the nesting passed 100 deep.
- **Large clips.** `rect(16000, 16000)` is an error on its line: lower its size or scale. A `rect`, `line`, `path`, `star`, `image` or `color` in 3D that casts no shadow is not refused for its size: it is drawn at the size it shows, softer where that is over the limit. One that casts a shadow is drawn whole, so the limit holds for it, and the error says it can drop `casts()`.

## Command line

The `origami` tool runs a script without opening a window. It is inside the app, at `/Applications/Origami.app/Contents/MacOS/origami`. To type only `origami`, add an alias to your shell's start-up file, such as `~/.zshrc`:

```sh
alias origami=/Applications/Origami.app/Contents/MacOS/origami
```

```sh
origami render edit.js out.mp4
origami render edit.js out.m4a
origami frame edit.js 2.5 still.png
origami ir edit.js
```

- `render` exports the video at the timeline's size, as H.264 with sound. A frame wider or taller than 4096 pixels is saved as HEVC. If `out.mp4` exists, it is replaced without asking.
- `render` to a name ending in `.m4a`, `.wav` or `.mp3` exports [only the sound](editor.html#export-only-the-sound). MP3 needs an ffmpeg that can make it.
- `render --dry-run` exports nothing and prints the ffmpeg command instead.
- `frame` saves one picture, at a time in seconds such as `2.5`, not `"0:02.5"`. A time between two frames saves the nearer one, as the playhead shows it. `--view=top`, `front`, `side` or `free` saves one of the [3D views](space.html#views) instead of the camera's.
- `ir` prints the timeline the script makes, as JSON: every clip with its start, end and values.
- `render` and `frame` refuse to write over a file the script reads.

The tool is a link to the app itself. The app runs as the tool whenever it is started under the name `origami`, or under any name with `ir`, `render` or `frame` as its first word.

### origami.lock

The first run writes `origami.lock` beside the script. It lists each media file with its size, length and a fingerprint, so later runs do not read the files again. Scripts in the same folder share it: each adds its own files. A file deleted from the script's folder is taken off the list the next time something is added to it.

When a file has changed since, `render` and `frame` stop with `changed since origami.lock (use --relock)`. Add `--relock` to read it again and update the lock. The app and `ir` always do.

### Media cache

The preview remembers what ffmpeg said about each file's frame rate and timings in `~/Library/Caches/Origami/media.json`. It is never kept in the project folder, so a project somebody sends you cannot bring its own answers. An answer is used again only while the file's size and dates and the installed ffmpeg are unchanged. The file is safe to delete: Origami asks ffmpeg again and writes a new one.
