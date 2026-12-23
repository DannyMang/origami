# Video

## video

Loads a video file.

```origami
video("clips/surf.mp4")
```

Playlist files (`.m3u8`, `.m3u` and ffmpeg concat lists) are not supported, in `video`, `sound` or `image`: use a video or sound file.

Origami reads H.264, HEVC (also 10-bit and HDR phone footage), AV1, ProRes, DNxHR, VP8, VP9, MPEG-2 and Motion JPEG video, GIFs, and AAC, MP3, Opus, Vorbis, FLAC, ALAC, WAV and AIFF sound. AV1 video plays and exports on every supported Mac: the Mac's own AV1 hardware decodes it on an M3 or later chip, and the included dav1d decoder does on M1 and M2 Macs and for the films that hardware does not take, such as 4:4:4 ones, with the same pictures either way. [Supported formats](supported-formats.html) has the whole list.

## sound

Loads an audio file.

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

PNG, JPEG, HEIC (iPhone photos), AVIF, JPEG XL, WebP, TIFF and more work: see [Supported formats](supported-formats.html). SVG does not: export it as PNG first.

## text

Draws text, centered. Options: size, color.

Options go in braces after the words. A name Origami does not know, such as `colour` for `color`, is an error on its line that says which option it most likely meant. The same holds for every call that takes options, `settings` included. `video`, `sound`, `image` and `color` take none: braces after the path or the colour do nothing, and the status bar says what to write instead, like `.volume()` for `{ volume: 0.1 }`.

```origami
settings({ size: [640, 360] })
text("summer 2026", { size: 96, color: "#ffcc00" }).for(3)
```

`font` takes a .ttf, .otf or .ttc file, or the name of an installed font. Works on `caption` too.

- A family's name, such as `"Gill Sans"`, gives its regular style. For another style write its full name: `"Gill Sans Bold"`. Capitals do not matter.
- The name of the font's file works too, and comes first. `"Avenir Next"` is a file whose first style is Bold, so for the regular one write `"Avenir Next Regular"`.

Text is drawn left to right in Latin, Cyrillic, Greek, Chinese, Japanese and Korean. Right-to-left writing such as Arabic and Hebrew is not joined or reordered yet, and emoji show as empty boxes.

Text supports Latin, Cyrillic, Greek, Chinese, Japanese and Korean. Arabic, Hebrew, Indic scripts and emoji are not supported yet.

```js
text("summer 2026", { font: "fonts/Minecraft.ttf" })
text("summer 2026", { font: "Impact" })
```

`background` puts a colour plate behind the text, and `align` lines up several lines `"left"`, `"center"` or `"right"`.

```origami
settings({ size: [640, 360] })
stack(
  color("#74ade8").for(3),
  text("day one\nyosemite valley", { size: 40, background: "#0008", align: "left" }).for(3),
)
```

`width` is the widest a row may be, as a share of the frame's width: `0.8` is four fifths of it. Longer text wraps onto more rows at its spaces, and text that fits is drawn as without it. A line break typed with `\n` still starts a row. A single word wider than the width is cut between letters, with no hyphen. Chinese, Japanese and Korean text wraps between characters. With a `background`, the width includes the plate's side padding, and one plate goes around all the rows. `align` lines the rows up. A number above 4, such as a width in pixels, is an error on its line.

```origami
settings({ size: [640, 360] })
stack(
  color("#1d2733").for(3),
  text("a long title wraps onto as many rows as it needs", { size: 40, width: 0.6 }).for(3),
)
```

The rows are worked out once, from the text's `size` and the frame's width. `scale` grows or shrinks the whole block without moving a word to another row, also when it is animated, and a smaller preview breaks at the same words as the export.

## caption

Draws smaller text near the bottom. It takes the same options as `text`.

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 4),
  caption("we made it").at(1).for(2),
)
```

A caption wraps at `width: 0.9`, nine tenths of the frame's width, unless you give another width. `width: null` turns wrapping off and keeps it on the rows you typed. A caption's top edge stays where it is, 0.84 of the way down the frame, so more rows grow downwards: at the default size on a 1920x1080 frame three rows fit and a fourth runs past the bottom edge. For long captions give a smaller `size`, or move them up with `.pos(null, 0.7)`, which keeps them centered across the frame.

## captions

Loads every caption from an .srt file. The file can be up to 16 MB and 262,144 lines, saved as UTF-8 or UTF-16.

A caption starts at the line with its times and runs to the next one, blank lines included. A number or name just above the times is left out. A caption that ends when it starts, or whose times are mistyped, is left out with a note naming its line.

A caption written on several lines in the file shows on several lines. Style marks in the file, `<i>`, `<b>`, `<u>`, `<font>` and position marks like `{\an8}`, are left out: every caption shows as plain words.

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  captions("subs.srt"),
)
```

Options in braces after the path style every caption of the file. They are the options of `caption`: `size`, `color`, `font`, `background`, `align` and `width`.

```js
captions("subs.srt", { size: 36, background: "#0008", width: 0.7 })
```

## color

Fills the frame with a color. `scale` and `pos` size and place it like a `rect` the size of the frame.

```origami
settings({ size: [640, 360] })
color("#74ade8").for(2)
```

Colours are hex: `"#rgb"`, `"#rrggbb"`, and with transparency `"#rgba"` or `"#rrggbbaa"`. `"#0008"` is half-see-through black. Click a colour in the script to pick it on a colour wheel. Anything else, such as `"red"`, is an error on its line.

## rect

Draws a rectangle, width and height in pixels, centered. Options: color, radius.

A shape is centered only until it is given a [pos](methods.html#pos), which places its top-left corner like any clip's: `rect(400, 120).pos(0.5, 0.5)` starts at the middle of the frame and reaches right and down from there. Add `.centered()` to place its middle instead. The same goes for `star`, `text` and `image`.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  rect(400, 120, { color: "#74ade8", radius: 12 }).for(3),
)
```

## line

Draws a line from one point to another. Points are shares of the frame: `0, 0` is the top left, `1, 1` the bottom right. Options: color, width.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  line(0.1, 0.5, 0.9, 0.5, { color: "#ffffff", width: 4 }).for(3),
)
```

## path

Draws a filled shape through a list of points. Points are shares of the frame, as for `line`. It needs at least three points, takes up to 10,000, and closes itself. Options: color, and `curve: true` to round the corners into a smooth curve that still passes through every point.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  path([[0.1, 0.8], [0.25, 0.2], [0.4, 0.8]], { color: "#ffcc00" }).for(3),
  path([[0.6, 0.5], [0.75, 0.2], [0.9, 0.5], [0.75, 0.8]], { color: "#74ade8", curve: true }).for(3),
)
```

Where the outline crosses itself, the overlap is left empty: five points drawn as a star leave a hole in the middle.

Each number in a point also takes keys or a function of time, so the shape can change. Here the top point slides right over two seconds:

```js
path([[0.3, 0.8], [keys([0, 0.3], [2, 0.7]), 0.2], [0.7, 0.8]])
```

With a `width`, in pixels, the path is not filled: it is the line through its points, open unless `closed: true`, and two points are enough. `dash: [dash, gap]` breaks the line into dashes, measured in pixels along it, and `dashOffset` slides them: negative moves them toward the end, and it takes keys. On such a path, [shown](motion.html#shown) draws only the first share of its length, so keys on it draw the line on.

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

Draws a star, centered: the number of points, then the outer and inner radius in pixels. Options: color. With a `pos`, the star's box is placed by its top-left corner, as for [rect](#rect): `star(5, 110, 46).pos(0.5, 0.5).centered()` puts its middle there.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  star(5, 110, 46, { color: "#ffcc00" }).rotate(keys([0, 0], [3, 144])).for(3),
)
```

A circle is a `rect` whose radius is half its side: `rect(80, 80, { radius: 40 })`.
