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

## dissolve

Goes between two clips of a `cat` and mixes the first into the second, as a cross dissolve does in other editors.

```origami
const intro = video("clips/surf.mp4").trim(1, 3)
const middle = video("clips/waterfall.mp4").trim(1, 3)
const outro = text("the end").for(2)
cat(intro, dissolve(), middle, dissolve(0.5), outro)
```

- In the timeline, cmd+t writes one between the selected clip and the next, or at every cut between the selected clips. See [Dissolve two clips](editor.html#dissolve-two-clips).
- `dissolve()` lasts 1 second and `dissolve(0.5)` half a second. It is centred on the cut and the `cat` stays as long as it was: the first clip plays on for half the dissolve after the cut, and the second starts half the dissolve before it.
- Each clip beside the dissolve is drawn as one whole picture, with everything inside it, and the two pictures are mixed. Text, shapes, see-through pictures, a `stack`, a merged group and clips smaller than the frame all mix without a dip in brightness, and nothing cuts off when the dissolve ends.
- 3D clips keep their order in depth while a dissolve runs: other 3D clips beside the `cat` stay in front of the two pictures or behind them as they were. A `camera` or `light` inside a clip beside the dissolve belongs to that clip, so a `cat` of two camera angles dissolves from one view into the other, each side drawn through its own camera and lit by its own lights. The two sides are still two pictures: a 3D clip on one side does not cut through a 3D clip on the other.
- The picture eases in and out, slow at both ends.
- A trimmed `video` or `sound` plays the part of its file just outside the trim there. Where the file has nothing more, the picture holds its last or its first frame. A clip with [`reverse`](methods.html#reverse) goes on backwards there: `clip.trim(2, 5).reverse()` starts from just after 5 seconds and ends just before 2.
- Sound fades at constant power, so two sounds that both have something to play stay as loud across the dissolve as on either side of it. Where a file has no sound outside its trim, its sound fades only over the part it has: out before the cut, or in after it.
- Any other clip, such as text, an image or a `stack`, is simply that much longer. Its keys, functions of time and `fade` still count from the cut, so adding a dissolve never shifts an animation: before the cut the clip holds the values it starts with, and after its end the values it ends with.
- A clip moved with `at` or `shift` still fades in over its own start, and the clip before it fades out over its own end. With a gap between them the picture passes through whatever lies below.
- First in a `cat`, a dissolve fades the first clip in from nothing; last, it fades the last clip out. Both happen inside the clip, which keeps its length.
- `.for()` on the `cat` still ends everything inside it, and `.speed()` on the `cat` shortens the dissolve with the clips.
- A dissolve takes half its length from each clip beside it. One that is longer than a clip has to give, two in a row, one outside a `cat` or one in a `cat` with no picture stops the script with an error on its line.
- In the timeline the two clips overlap for the length of the dissolve, each with its curve drawn on it. Trimming, splitting and moving them works from the cuts written in the script. A trim stops where the dissolve would no longer fit and a split inside the dissolve is refused. Deleting or cutting a clip also removes the dissolves beside it, and leaves the clip alone, with the reason in the status bar, when the script would stop on a dissolve without it.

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
