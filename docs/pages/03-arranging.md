# Arranging

`cat` plays clips one after another and `stack` plays them at the same time. Either can go inside the other, so a whole edit is usually one `stack` with a `cat` of footage in it.

## cat

Plays clips one after another.

```origami
const intro = video("clips/surf.mp4").trim(0, 2)
const middle = video("clips/waterfall.mp4").trim(0, 2)
const outro = text("the end").for(1)
cat(intro, middle, outro)
```

- A clip with no length of its own, such as text, a colour or an image without `for`, lasts 5 seconds.
- A `sound` does not take a turn. It starts with the `cat` and plays under the other clips, unless `at` moves it.

## stack

Plays clips at the same time. Later clips draw on top.

```origami
const footage = video("clips/waterfall.mp4").trim(0, 4)
const music = sound("music/track.mp3").trim(0, 4)
stack(footage, text("title"), music)
```

A clip with no length of its own, such as text, lasts until the longest clip in the stack ends. When no clip in the script has a length, the video is 5 seconds long.

The same goes for a `stack` inside another: one in which no clip has a length has none itself, so its clips last until the longest clip around it ends, or 5 seconds in a `cat`. Here both squares stay to the end:

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(4),
  stack(rect(90, 90).pos(0.2, 0.4), rect(90, 90).pos(0.6, 0.4).at(1)),
)
```

A clip with no length that starts when its stack has already ended is never seen, and the status bar says so. Give it one with [for](methods.html#for).

## merge

Turns a `stack` or `cat` into a merged group: its clips are drawn together into one picture the size of the frame, and methods on the group change that picture as a whole.

Without `merge`, a method on a `stack` or `cat` goes to each clip inside on its own. Below, both pairs of circles are half see-through. The top pair is not merged, so where the circles overlap you see both layers. The bottom pair is merged, so it fades as one shape.

```origami
settings({ size: [640, 360] })
const apart = stack(
  rect(160, 160, { color: "#e04040", radius: 80 }).pos(0.3, 0.05),
  rect(160, 160, { color: "#e04040", radius: 80 }).pos(0.45, 0.05),
)
const merged = stack(
  rect(160, 160, { color: "#e04040", radius: 80 }).pos(0.3, 0.5),
  rect(160, 160, { color: "#e04040", radius: 80 }).pos(0.45, 0.5),
).merge()
stack(
  color("#203040").for(3),
  apart.opacity(0.5),
  merged.opacity(0.5),
)
```

- On a merged group, `scale`, `pos`, `rotate`, `opacity`, `fade`, `blend`, `matte`, `fps`, the colour methods and the [effects](methods.html#effects) change the whole picture. `scale` and `rotate` work around the middle of the frame.
- `volume` and `mute` still go to each clip inside. `at` and `shift` move the whole group.
- `fade` on a merged group fades its picture and its sound.
- `for` sets how long the group lasts: clips inside that would run longer are cut at its end, sound included. `loop` repeats the whole group. A `for` written after `loop` is the length of all the repeats together: see [loop](methods.html#loop).
- `trim`, `speed` and `reverse` on a merged group stop the script with an error on their line. Trim and reverse the clips inside, and write `speed` before `merge`, as in `stack(a, b).speed(2).merge()`, which speeds up each clip inside.
- Merged groups and mattes can sit inside each other up to 16 deep. One more is an error on its line.

## matte

Shows a clip only through another clip, called its matte. It works like a stencil: where the matte is drawn, the clip shows, and everywhere else you see what is behind the clip. The matte itself is never drawn.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  video("clips/waterfall.mp4").trim(0, 3).matte(text("WILD", { size: 200 })),
)
```

A second argument picks how the matte is read. Luma means brightness.

| Mode | The clip shows |
|---|---|
| `"alpha"` | where the matte is drawn. Half see-through parts show it half. The default |
| `"alphaInverted"` | where the matte is not drawn |
| `"luma"` | where the matte is bright: fully under white, half under grey, not at all under black or where nothing is drawn |
| `"lumaInverted"` | where the matte is dark |

```js
clip.matte(title, "alphaInverted")   // the clip everywhere except the title's letters
```

To round a picture's corners, use a `rect` of the size the picture is drawn at. A 16:9 picture [fits](methods.html#scale) this 640 by 360 frame exactly, so at `scale(0.6)` it is 384 by 216:

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  image("valley.jpg").scale(0.6).matte(rect(384, 216, { radius: 20 })),
)
```

- Any clip can be a matte: text, a shape, an image, a video, or a `stack` of them. It can move and animate like any clip.
- A matte cuts where it is drawn, in the frame. It does not follow the depth, parent or turns of the clip it cuts: to cut a clip in 3D, give the matte the same ones, as in [Mattes in 3D](space.html#mattes-in-3d).
- To move a clip and its matte together, merge them: `stack(clip.matte(shape)).merge().pos(0.1, 0)`.
- A clip takes one matte. To show it through either of two, stack them: `.matte(stack(a, b))`. To show it only where both are drawn, give the matte its own: `.matte(a.matte(b))`.
- A matte that is a [merged group](#merge), or that has a matte of its own, cuts with its whole finished picture: its scale, place, effects and own matte included.
- The matte starts when its clip starts, and its keys count from there. `at` and `shift` on the matte move it later or earlier from there.
- A matte with no length of its own, such as text or a shape, lasts as long as the clip. One with its own length ends then, or where the clip ends if that comes first: a matte never makes the video longer.
- Before the matte starts and after it ends, the clip is hidden, or shows in full with an inverted mode.
- A matte is never heard: a video used as a matte gives only its picture.
- The [pen tool](editor.html#pen-tool) draws a shape to use as a matte.

## blend

Sets how a clip mixes with what is under it, called its blend mode.

| Mode | What it does |
|---|---|
| `"normal"` | covers what is under it. The default |
| `"multiply"` | multiplies the colours: white leaves the picture below as it is, black makes it black, and a colour tints it like coloured glass |

Use `"multiply"` for shadows, colour washes, and paper or dirt textures.

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  color("#ff9040").for(3).blend("multiply"),
)
```

The frame starts black, so a multiplied clip with nothing under it is black too.
