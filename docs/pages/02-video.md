# Video

These functions make clips: footage, sound, pictures, text, colours and shapes. Put them together with [cat and stack](arranging.html), and change them with [methods](methods.html).

Options go in braces after the other values, as in `text("hi", { size: 96 })`. A name Origami does not know, such as `colour` for `color`, is an error on its line that says which option it most likely meant. The same holds for every call that takes options, `settings` included. `video`, `sound`, `image` and `color` take no options: braces after the path or the colour do nothing, and the status bar says which [method](methods.html) to write instead, like `.volume()` for `{ volume: 0.1 }`.

## video

Loads a video file.

```origami
video("clips/surf.mp4")
```

Origami reads H.264, HEVC, AV1, ProRes, VP9, GIF and more: [Supported formats](supported-formats.html) has the whole list. Playlist files (`.m3u8`, `.m3u` and ffmpeg concat lists) are not supported, in `video`, `sound` or `image`: use a video or sound file.

A file whose picture starts more than 25 ms after its sound begins at its first picture, as in Premiere Pro. The sound before that picture is not played, the clip is as long as the rest of the file, and [trim](methods.html#trim) times count from that picture. `sound` of such a file is cut the same way.

A clip at another frame rate than the project's, or sped up or slowed, shows on each frame of the video the source frame that is on screen at that frame's time, in the preview and in the export. When about one source frame passes on each frame of the video, as with footage at the project's own rate or within 1 % of it, each source frame goes to the nearest frame of the video instead. A recording whose frames come a little early or late, as from a phone, a webcam or a browser, is shown as if they came at its average rate. When its frames fit no steady rate, they keep their real times, to the nearest frame of the video.

## sound

Loads a sound file: AAC, MP3, Opus, Vorbis, FLAC, ALAC, WAV or AIFF. A video file works too, and gives only its sound.

```origami
settings({ size: [640, 360] })
sound("music/track.mp3").trim(0, 4)
```

## image

Loads a still image.

```origami
settings({ size: [640, 360] })
image("valley.jpg").for(3)
```

PNG, JPEG, HEIC (iPhone photos), AVIF, JPEG XL, WebP, TIFF and more work: see [Supported formats](supported-formats.html#pictures). SVG does not: export it as PNG first. An animated GIF goes in `video`.

## text

Draws text in the middle of the frame.

```origami
settings({ size: [640, 360] })
text("summer 2026", { size: 96, color: "#ffcc00" }).for(3)
```

| Option | What it takes | Default |
|---|---|---|
| `size` | the font size in pixels, 0 or more | 72. On a `caption`, 44 at 1080p, [scaled to the frame](#caption) |
| `color` | a [colour](#color) | `"#ffffff"` |
| `font` | a `.ttf`, `.otf` or `.ttc` file, or the name of an installed font, such as `"Impact"` or `"Helvetica Neue"` | Helvetica Neue |
| `background` | a colour for a plate behind the text | none |
| `outline` | a colour for a line around the letters | none |
| `outlineWidth` | how far the outline reaches out from the letters, in pixels | a sixteenth of `size` |
| `align` | `"left"`, `"center"` or `"right"`, to line up several rows | `"center"` |
| `width` | the widest a row may be, as a share of the frame's width | none, or 0.9 on a `caption` |

- A font family's name, such as `"Gill Sans"`, gives its regular style. For another style write its full name: `"Gill Sans Bold"`. Capitals do not matter.
- The name of the font's file works too, and comes first. `"Avenir Next"` is a file whose first style is Bold, so for the regular one write `"Avenir Next Regular"`.

```js
text("summer 2026", { font: "fonts/Minecraft.ttf" })
text("summer 2026", { font: "Impact" })
```

A font file that holds several weights draws the first one in the file, and there is no option for the weight. For another weight, use a font that has it in a file of its own.

A line break typed with `\n` starts a new row.

```origami
settings({ size: [640, 360] })
stack(
  color("#74ade8").for(3),
  text("day one\nyosemite valley", { size: 40, background: "#0008", align: "left" }).for(3),
)
```

An `outline` keeps text readable over a busy picture. It is drawn behind the letters, with round corners, so the letters keep their full shape.

```origami
settings({ size: [640, 360] })
stack(
  color("#74ade8").for(3),
  text("day one", { size: 96, outline: "#000000", outlineWidth: 8 }).for(3),
)
```

- Adding an outline or changing its width does not move the letters or the rows. The outline reaches past the text's box, which `pos` and `width` go by.
- It is at most half as wide as the text's `size`. `scale` grows it with the letters.
- A see-through text colour lets the outline show through the letters.
- With `each`, letters that have different opacities are drawn one by one, so their outlines can show through each other where they meet. Letters that share one opacity, as in typed text that fades out, look like one piece.

With a `width`, longer text wraps onto more rows. `0.8` is four fifths of the frame; a number above 4, such as a width in pixels, is an error on its line. Text that already fits is not changed.

```origami
settings({ size: [640, 360] })
stack(
  color("#1d2733").for(3),
  text("a long title wraps onto as many rows as it needs", { size: 40, width: 0.6 }).for(3),
)
```

- Text wraps at its spaces. A single word wider than the width is cut between letters, with no hyphen. Chinese, Japanese and Korean text wraps between characters.
- With a `background`, the width includes the plate's side padding, and one plate goes around all the rows.
- The rows are worked out once, from the text's `size` and the frame's width. `scale` grows or shrinks the whole block without moving a word to another row, also when it is animated. A smaller preview breaks at the same words as the export.

Text works in Latin, Cyrillic, Greek, Chinese, Japanese and Korean, and is drawn left to right. Arabic, Hebrew and Indic scripts are not supported yet: their letters are not joined or reordered. Emoji show as empty boxes.

## caption

Draws smaller text near the bottom of the frame. It takes the same [options as text](#text).

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 4),
  caption("we made it").at(1).for(2),
)
```

- A caption wraps at nine tenths of the frame's width unless you give another `width`. `width: null` turns wrapping off and keeps it on the rows you typed.
- Without a `size` it scales with the frame's shorter side: 44 pixels at 1920x1080 and 1080x1920, 29 at 1280x720, 88 in 4K.
- Its top edge sits 0.84 of the way down the frame, so more rows grow downwards. At the default size on a 1920x1080 frame three rows fit and a fourth runs past the bottom edge. For long captions give a smaller `size`, or move them up with `.pos(null, 0.7)`, which keeps them centered across the frame.

## captions

Loads every caption from an .srt file. The file can be up to 16 MB and 262,144 lines, saved as UTF-8 or UTF-16.

A caption starts at the line with its times and runs to the next one, blank lines included. A number or name just above the times is left out. A caption that ends when it starts, or that has a mistyped arrow or spaces inside its times, is left out with a note naming its line. A time that cannot be read, or an end before its start, stops the script with an error naming the line.

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  captions("subs.srt"),
)
```

The [options of caption](#caption) after the path style every caption of the file.

```js
captions("subs.srt", { size: 36, background: "#0008", width: 0.7 })
```

- A caption written on several lines in the file shows on several lines.
- Style marks in the file, `<i>`, `<b>`, `<u>`, `<font>` and position marks like `{\an8}`, are left out: every caption shows as plain words.
- Captions whose times overlap are stacked: the later one goes above the one already showing. Once you place them yourself with `pos`, they are not stacked.
- A WebVTT (`.vtt`) file loads too, but its own tags, such as `<v Bob>`, are drawn as words.

## color

Fills the frame with a colour. `scale` and `pos` size and place it like a `rect` the size of the frame.

```origami
settings({ size: [640, 360] })
color("#74ade8").for(2)
```

Colours are hex: `"#rgb"`, `"#rrggbb"`, and with transparency `"#rgba"` or `"#rrggbbaa"`. `"#0008"` is half-see-through black. The `#` may be left out. Click a colour in the script to pick it on a colour wheel. Anything else, such as `"red"`, is an error on its line.

## rect

Draws a rectangle in the middle of the frame. Give its width and height in pixels. Options: `color` (default white) and `radius`, the corner radius in pixels (default 0).

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  rect(400, 120, { color: "#74ade8", radius: 12 }).for(3),
)
```

A circle is a `rect` whose radius is half its side: `rect(80, 80, { radius: 40 })`.

A shape sits in the middle only until it is given a [pos](methods.html#pos), which places its top-left corner like any clip's. `rect(400, 120).pos(0.5, 0.5)` starts at the middle of the frame and reaches right and down from there. Add `.centered()` to place its middle instead. The same goes for `star`, `text` and `image`.

## line

Draws a line from one point to another. Points are shares of the frame: `0, 0` is the top left, `1, 1` the bottom right. Options: `color` (default white) and `width` in pixels (default 4).

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  line(0.1, 0.5, 0.9, 0.5, { color: "#ffffff", width: 4 }).for(3),
)
```

## path

Draws a filled shape through a list of points. Points are shares of the frame, as for `line`. It needs at least three points, takes up to 10,000, and closes itself.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  path([[0.1, 0.8], [0.25, 0.2], [0.4, 0.8]], { color: "#ffcc00" }).for(3),
  path([[0.6, 0.5], [0.75, 0.2], [0.9, 0.5], [0.75, 0.8]], { color: "#74ade8", curve: true }).for(3),
)
```

| Option | What it does | Default |
|---|---|---|
| `color` | the colour of the fill or the line | white |
| `curve` | `true` rounds the corners into a smooth curve that still passes through every point | `false` |
| `width` | draws a line through the points, this many pixels wide, instead of filling the shape | filled |
| `closed` | `true` joins the last point of a line to the first | `false` |
| `dash` | `[dash, gap]` breaks a line into dashes, in pixels along it. Needs a `width` | none |
| `dashOffset` | slides the dashes along the line, in pixels. Negative moves them toward the end. Takes [keys](motion.html#keys) | 0 |

Where the outline of a filled path crosses itself, the overlap is left empty: five points drawn as a star leave a hole in the middle.

To make a hole, go round the outline and back to its first point, then round the hole and back to its first point, all in one list:

```origami
settings({ size: [640, 360] })
const outline = [[0.3, 0.2], [0.7, 0.2], [0.7, 0.8], [0.3, 0.8], [0.3, 0.2]]
const hole = [[0.4, 0.35], [0.6, 0.35], [0.6, 0.65], [0.4, 0.65], [0.4, 0.35]]
stack(
  color("#203040").for(3),
  path([...outline, ...hole], { color: "#ffcc00" }).for(3),
)
```

Each number in a point also takes [keys](motion.html#keys) or a [function of time](motion.html#functions-of-time), so the shape can change. Here the top point slides right over two seconds:

```js
path([[0.3, 0.8], [keys([0, 0.3], [2, 0.7]), 0.2], [0.7, 0.8]])
```

With a `width`, two points are enough. [shown](motion.html#shown) then draws only the first share of the line's length, so keys on it draw the line on:

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  path([[0.1, 0.7], [0.3, 0.3], [0.5, 0.7], [0.7, 0.3], [0.9, 0.7]], {
    color: "#ffcc00", curve: true, width: 6, dash: [26, 16], dashOffset: keys([0, 0], [3, -120]),
  }).shown(keys([0, 0], [1.5, 1])).for(3),
)
```

The [pen tool](editor.html#pen-tool) draws a path by clicking in the picture.

## star

Draws a star in the middle of the frame. Give the number of points, from 2 to 100, then the outer and inner radius in pixels. Option: `color` (default white). With a [pos](methods.html#pos), the star's box is placed by its top-left corner, as for [rect](#rect): `star(5, 110, 46).pos(0.5, 0.5).centered()` puts its middle there.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  star(5, 110, 46, { color: "#ffcc00" }).rotate(keys([0, 0], [3, 144])).for(3),
)
```
