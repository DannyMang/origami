# Basics

## Script

Plain JavaScript. The last expression is the video.

```origami
stack(
  video("clips/surf.mp4").trim(0, 3),
  text("hello"),
)
```

## Time

Seconds, or a "m:ss" string. `"0:05.5"` and `"1:02:03"`, with hours, work too. A time can be up to 24 hours.

```origami
const clip = video("clips/waterfall.mp4")
cat(
  clip.trim(1, 3),
  clip.trim("0:05", "0:07"),
)
```

## Folders

Paths are relative to the script. Build them with variables. The extension is optional, except in `model()`: a model's file often shares its name with others, like the `.bin` beside a `.gltf` or the `.mtl` beside an `.obj`.

```origami
let folder = "clips"
let file_1 = video(folder + "/surf")
file_1.trim(0, 2)
```

## settings

Sets frame rate and output size. `fps` is a whole number from 1 to 240. `size` takes numbers up to 16384. Video files need even sizes, so an odd number is rounded up and the status bar says so.

Without it, the video runs at 30 frames a second and takes the size of the first video in the script, or 1920 by 1080 when there is none.

```origami
settings({ fps: 24, size: [480, 270] })
video("clips/surf.mp4").trim(0, 2)
```

`shutter` turns on [motion blur](space.html#motion-blur) for clips in 3D. It is the shutter angle in degrees, from 0 to 720; `0`, the default, is off.

Two more keys change only the preview, never the export:

| Key | Values | Default |
|---|---|---|
| `preview` | `"auto"`, `"full"`, `"half"`, `"quarter"` | `"auto"`: as sharp as the screen shows it, at most 1920 wide while playing |
| `proxy` | `true`, `false` | `true`: while scrubbing, DJI clips show their low-resolution `.LRF` file, then the full frame when you let go |

The ⋯ menu in the timeline bar has a preview row that writes `preview` for you.

The preview is never drawn more than 8192 pixels on its long side, also with `"full"`. A bigger timeline is previewed smaller and exports at its full size.

## Limits

A script is stopped, with an error, when its own code runs for more than 10 seconds, when working out every animated value on its timeline after that brings the whole to more than about 30 seconds, or when it uses more than 2 GB of memory. While it is still reading new media files it gets up to 5 minutes.

Loops are counted as well: more than 100 million passes stop the script with "a loop ran more than 100 million times, so the script was stopped: check that it can end", however fast they ran. All the loops written directly in one function, or directly at the top of the script, share one count, loops inside loops included, so a loop of 12,000 passes inside another of 12,000 is over it. A function called from a loop starts its own count on every call, so moving the inner loop into a function avoids the limit.

A script that makes more than 100,000 clips, a value animated over more than 10 million frames, a timeline over 16 MB as text, or more than 1,048,576 animated values is an error too. A function that calls itself without end is stopped with "a function called itself too many times, so the script was stopped: check that it can end". Brackets nested more than 100 deep are an error as well; brackets inside quoted text, backtick text and comments do not count.

A clip that would be drawn over 16384 pixels on a side, or over 64 million pixels in all when that is more than the whole frame, such as `rect(16000, 16000)`, is an error on its line: lower its size or scale. So is a path with more than 10,000 points, a text over 10,000 characters or a clip name that long (split a long text into several clips), and cat and stack nested inside each other more than about 125 deep, as `reel = cat(reel, clip)` in a long loop makes them: the error names the line where the nesting passed 100 deep, and putting the clips in a list passed to one `cat` avoids it. A `rect`, `line`, `path`, `star`, `image` or `color` in 3D that casts no shadow is not refused for its size: it is drawn at the size it shows, softer where that is over the limit. One that casts a shadow is drawn whole, so the limit holds for it, and the error says it can drop `casts()`.

## Command line

The `origami` tool runs a script without opening a window. It is inside the app, at `/Applications/Origami.app/Contents/MacOS/origami`, as a link to the app itself, so there is nothing more to install. To type just `origami`, add an alias to your shell's start-up file, such as `~/.zshrc`:

```sh
alias origami=/Applications/Origami.app/Contents/MacOS/origami
```

The app runs as the tool whenever it is started under the name `origami`, or under any name with `ir`, `render` or `frame` as its first word.

```sh
origami render edit.js out.mp4
origami frame edit.js 2.5 still.png
origami ir edit.js
```

- `render` exports the video at the timeline's size, as H.264 with sound. A frame wider or taller than 4096 pixels is saved as HEVC. It writes over `out.mp4` if it is there.
- `render --dry-run` exports nothing and prints the ffmpeg command instead.
- `frame` saves one picture, at a time in seconds. A time between two frames saves the nearer one, as the playhead shows it. `--view=top`, `front`, `side` or `free` saves one of the [3D views](space.html#views) instead of the camera's.
- `ir` prints the timeline the script makes, as JSON: every clip with its start, end and values.
- `render` and `frame` refuse to write over a file the script reads.

The first run writes `origami.lock` beside the script. It lists each media file with its size, length and a fingerprint, so later runs do not read the files again. Scripts in the same folder share it: each adds its own files. A file deleted from the script's folder is taken off the list the next time something is added to it. When a file has changed since, `render` and `frame` stop with `changed since origami.lock (use --relock)`. Add `--relock` to read it again and update the lock. The app and `ir` always do.

The preview also remembers what ffmpeg said about each file's frame rate and timings, in `~/Library/Caches/Origami/media.json` on your Mac, never in the project folder, so a project somebody sends you cannot bring its own answers. An answer is used again only while the file's size and dates and the installed ffmpeg are unchanged. The file is safe to delete; Origami asks ffmpeg again and writes a new one.
