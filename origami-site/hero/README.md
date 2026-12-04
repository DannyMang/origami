# Hero clips

The three clips the landing-page hero cycles through are Origami exports of the scripts in this folder. Nothing is drawn on them afterwards.

| Script | Clip on the site |
|---|---|
| `misprint.js` | `public/media/misprint.mp4` |
| `ink.js` | `public/media/ink.mp4` |
| `marks.js` | `public/media/marks.mp4` |

`carve.mp4` is the footage all three use: the first 9 seconds of a free Pexels clip, https://www.pexels.com/video/person-doing-snowboard-6947508/.

## Re-render a clip

From this folder, with the engine built (`cargo build --release --manifest-path ../../origami-engine/Cargo.toml`):

```sh
../../origami-engine/target/release/origami render ink.js ink-raw.mp4
ffmpeg -i ink-raw.mp4 -t 4 -an -c:v libx264 -preset slow -crf 27 -maxrate 3500k -bufsize 7000k \
  -pix_fmt yuv420p -movflags +faststart ../public/media/ink.mp4
ffmpeg -i ../public/media/ink.mp4 -frames:v 1 -q:v 4 -update 1 ../public/media/ink.jpg
```

The second command only shrinks the file for the web and cuts it to 4 seconds; the third makes the poster the page shows before the video loads. Expect roughly 15 seconds for `misprint`, 45 for `ink` and 3 minutes for `marks` on an M3.

- `-t 4` matters for `marks.js`: its export comes out 7.8 seconds long with the last 3.8 black.
- The raw exports and `origami.lock` are ignored by git.

## If you change a script

The hero shows the end of each script in its code pane. That text is in `components/demo.tsx`, in the `looks` list, and is meant to match the last lines of the script exactly, apart from where lines wrap. Update it when the end of a script changes.
