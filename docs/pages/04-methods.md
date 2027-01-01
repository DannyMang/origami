# Methods

A method changes one thing about a clip: `clip.trim(0, 3).fade(1)`. Each call returns a new clip, so methods chain. On a `stack` or `cat`, most methods go to each clip inside; [merge](arranging.html#merge) makes them change the group as one picture.

Writing the same method twice on one clip:

- `speed`, `volume`, `scale` and `opacity` multiply: `.speed(2).speed(2)` is four times as fast. A muted clip stays silent.
- `shift` adds up, and each [effect](#effects) is applied again.
- A second [`reverse`](#reverse) cancels the first.
- For most others the last call wins. A second [loop](#loop) can repeat the first, and a second [matte](arranging.html#matte) is an error.

The colour methods are on [Color](color.html), and the 3D ones on [3D](space.html).

## trim

Keeps the part of a file between two times. With one time, it keeps from there to the end of the file.

```origami
video("clips/waterfall.mp4").trim("0:02", "0:05")
```

- An end at or before the start, or a start past the end of the file, is an error.
- A start before 0 plays from the start of the file, with a note: to keep the last 2 seconds of a 20-second file, write `trim(18)`.
- An end more than 0.05 s past the end of the file gets a note, and the clip plays to the file's end.
- On a `stack` or `cat` it is an error: trim the clips inside.

## for

Sets how long the clip lasts. On a `stack` or `cat`, clips inside that would run longer are cut at its end, sound included.

```origami
settings({ size: [640, 360] })
text("hi").for(3)
```

- On a trimmed video or sound, `for` can shorten the clip but never plays past the end of the trim. `video("a.mp4").trim(0, 2).for(1)` lasts 1 second. With `.for(4)` it still lasts 2 seconds and the status bar says "line 1: for(4) is longer than the trim, which lasts 2 seconds".
- A trim with one time ends at the end of the file, and `speed` counts: a 2-second trim at `.speed(2)` lasts 1 second.
- On a video with no `trim`, a `for` longer than the file holds the last frame until the end.
- Written after [`loop`](#loop), `for` sets the length of the whole clip instead of one repeat.

## at

Sets when the clip starts inside its `stack` or `cat`, counted from where that one starts.

```origami
stack(
  video("clips/surf.mp4").trim(0, 4),
  text("hi").at("0:02"),
)
```

## shift

Moves the clip later by a number of seconds, or earlier if negative. In a `cat`, the clips after it stay where they are.

```origami
cat(
  video("clips/surf.mp4").trim(0, 3),
  text("early").for(2).shift(-1),
)
```

## speed

Plays faster or slower: 2 is twice as fast, 0.5 half speed. On a `stack` or `cat`, each clip inside plays faster or slower on its own. A [merged group](arranging.html#merge) takes it before `merge`: `stack(a, b).speed(2).merge()`.

Range: 0.001 to 1000. A speed outside it is an error on the clip's line.

```origami
video("clips/waterfall.mp4").trim(0, 6).speed(2)
```

## reverse

Plays the clip backwards: the same part of the video or sound, last frame first. The clip keeps its place and its length. A video's sound plays backwards with it; add `mute()` to drop it.

- `trim` and `speed` choose the part and its pace as before, wherever `reverse` is written in the chain: `clip.trim(2, 5).reverse()` and `clip.reverse().trim(2, 5)` both play from 5 seconds back to 2.
- A reversed clip that is cut short loses the end of what it plays, as a forward clip does. `clip.trim(0, 10).reverse().for(4)` plays from 10 seconds back to 6, and so does the clip when its `stack` or `cat` ends after 4 seconds, or when a `for` after `loop` cuts its last repeat.
- Only the footage turns round. Keys, fades and effects still run forwards, and with [`fps`](#fps) the steps still count from the clip's start.
- With [`loop`](#loop), every repeat plays backwards.
- Text, shapes and images look the same either way.
- A `stack`, a `cat`, a merged group and a `model` stop the script with an error on the line. Reverse the clips inside, and write the clips of a `cat` in the opposite order.
- The first time a reversed sound plays or exports, Origami turns it round into a file in its cache, about 23 MB for each minute, and uses that file from then on.
- A video can only be read from a keyframe on, so stepping back through one whose keyframes are far apart is slow. When they are more than 224 frames apart, or more than about 110 at 4K, as in many screen recordings, Origami first copies the part that plays into its cache with every frame a keyframe. That takes from 0.5 GB for each minute of clean 1080p to 9 GB for grainy 4K. The preview reads the file itself until the copy is ready, and an export waits for it.
- Some videos get no copy: MPEG-TS, MPEG and FLV files, damaged files, unusual colour formats, 4:2:2 footage that is turned on its side, and any video whose copy would not fit. The clip looks the same and only takes longer.
- No video is copied once these files together would pass 16 GB, or a quarter of the space there would be without them if that is less. Origami makes room by removing copies that no preview or export is using, and sounds it has not used for an hour, oldest first. Clearing the media cache in Settings removes them all.
- A reversed video usually takes two to six times as long to export as the same clip forwards, and up to 1 GB more memory at 4K. The first export also makes the copy, and later ones are quicker: a 4K minute took about five times as long as forwards the first time and up to four times after that. For a small video the copy can cost more time than it saves. With far-apart keyframes and no copy it can take ten times as long or more.

On the timeline a reversed clip shows its pictures and its waveform in the order they play, and dragging an edge trims the part of the source that plays there.

```origami
video("clips/waterfall.mp4").trim(0, 3).reverse()
```

## fps

Plays the clip at its own, lower frame rate. Each picture is held until the next, so movement steps instead of gliding, like stop motion. Its video, keys, fades and effects all step; its sound does not.

Range: above 0, up to 240. A number above the video's frame rate changes nothing.

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(2),
  text("smooth", { size: 48 }).for(2).pos(keys([0, 0], [2, 0.7]), 0.2),
  text("stepped", { size: 48 }).for(2).pos(keys([0, 0], [2, 0.7]), 0.6).fps(6),
)
```

This is not `settings({ fps })`, which sets the frame rate of the whole video.

To freeze a frame, start a trim at its time and give it a very low `fps`. `for` is how long it holds, up to the length of the file left after that time:

```origami
const clip = video("clips/surf.mp4")
cat(
  clip.trim(0, 2),
  clip.trim(2).fps(0.001).for(2).mute(),
  clip.trim(2, 4),
)
```

## volume

Scales loudness: 1 leaves it as it is, 0.5 is half, 2 is double, 0 is silent.

Range: 0 to 1000. A volume outside it is an error on the clip's line. It takes a plain number, not keys. In the timeline, drag the line on a sound's bar to change it. A sound at 0 keeps its bar and its time.

```origami
settings({ size: [640, 360] })
const music = sound("music/track.mp3").trim(0, 3)
music.volume(0.4)
```

To lower music while somebody speaks, play it quietly all the way through and add a second, louder copy where nobody speaks. The copies line up when `at` is the time the second one is trimmed from. Here the speech runs from 3 to 6 seconds:

```origami
const music = sound("music/track.mp3")
stack(
  video("clips/waterfall.mp4").trim(0, 9).mute(),
  music.trim(0, 9).volume(0.2),
  music.trim(0, 3).volume(0.8).fade(0, 0.3),
  music.trim(6, 9).at(6).volume(0.8).fade(0.3, 0),
)
```

## mute

Silences the clip. It keeps its place and its length: when a muted sound goes on after the picture, the video goes on with it, black and silent.

```origami
video("clips/surf.mp4").trim(0, 3).mute()
```

## fade

Fades in and out, in seconds: `.fade(1, 2)` fades in over 1 second and out over 2. One number fades both ends by that much. The picture fades to see-through and the sound to silence.

```origami
video("clips/waterfall.mp4").trim(0, 4).fade(1, 2)
```

Two more numbers bend the fades, first the one in, then the one out. Each is how far up the fade is at its halfway point, from 0.05 to 0.95. 0.5 is a straight line, and what you get without them. A higher number stays bright and loud for longer, a lower one stays dark and quiet for longer.

```origami
video("clips/waterfall.mp4").trim(0, 4).fade(1, 2, 0.7, 0.3)
```

- On the [timeline](editor.html#timeline), a fade shows as a curve on the clip, with a dot to drag.
- The order of `fade` and [`loop`](#loop) matters. `music.loop(4).fade(0, 2)` fades out once, at the end of the last repeat. `music.fade(0, 2).loop(4)` fades every repeat.
- After `loop`, a `stack` or `cat` fades once as a whole. Otherwise each clip inside fades on its own, unless the group is [merged](arranging.html#merge).
- On a merged group, the picture and the sound fade together.

## scale

Resizes the picture: 1 leaves it as it is, 0.5 is half as wide and half as tall. Takes [keys](motion.html#keys).

```origami
video("clips/surf.mp4").trim(0, 2).scale(0.5)
```

At scale 1 a video or image is drawn as big as fits inside the frame with nothing cut off, whatever its size in pixels. When its shape differs from the frame's, the rest of the frame stays empty.

To fill the frame instead, divide the wider shape by the narrower one. 16:9 footage in a 9:16 frame needs (16 / 9) / (9 / 16), which is 3.17, and loses its sides:

```origami
settings({ size: [360, 640] })
video("clips/surf.mp4").trim(0, 2).scale(3.17)
```

Text and shapes are not fitted: their sizes are in pixels of the video.

## pos

Places the clip's top-left corner, in shares of the frame, not pixels: `0, 0` is the top left of the frame, `1, 1` the bottom right. `null` centres the clip on that axis. Both take [keys](motion.html#keys).

`.pos(640, 360)` puts the clip 640 frames to the right, out of sight, and the status bar says so. For a place in pixels, divide by the size: `.pos(640 / 1920, 360 / 1080)`.

```origami
const clip = video("clips/surf.mp4").trim(0, 3)
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  clip.scale(0.3).pos(0.65, 0.05),
  text("low").pos(null, 0.8),
)
```

Add `.centered()` to make `pos` place the clip's middle instead of its corner: `text("hi").pos(0.25, 0.5).centered()`. After Effects places a layer this way, and it is the easier way to place clips in [3D](space.html).

## opacity

How solid the picture is: 1 is solid, 0.5 half see-through, 0 invisible. Takes [keys](motion.html#keys).

Range: 0 to 1. A number outside it is brought to the nearest end, and the status bar says so.

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  video("clips/surf.mp4").trim(0, 3).scale(0.5).opacity(0.5),
)
```

## rotate

Turns the picture around its centre, in degrees: positive is clockwise, negative the other way. Takes [keys](motion.html#keys).

```origami
settings({ size: [640, 360] })
text("tilted", { size: 96 }).for(3).rotate(-10)
```

## loop

Repeats the clip. On a `stack` or `cat`, the whole group repeats.

The order of `for` and `loop` matters:

- `for` before `loop` is the length of one repeat: `text("hi").for(10).loop(3)` lasts 30 seconds.
- `for` after `loop` is the length of the whole clip, and the repeats are cut there: a 1-second clip with `.loop(3).for(2.5)` lasts 2.5 seconds and stops halfway through its third repeat. If that is longer than all the repeats together, the clip stays as long as its repeats and the status bar says so, as in "line 1: for(30) is longer than the 3 repeats, which last 3 seconds".
- A clip with no length of its own, such as `text("hi").loop(3).for(6)`, splits the time evenly: three repeats of 2 seconds.
- A second `loop` after that repeats the cut clip: `.loop(3).for(2.5).loop(2)` lasts 5 seconds.
- A [`fade`](#fade) before `loop` fades every repeat; after it, the whole clip once.

Range: a whole number from 1 to 1000.

```origami
video("clips/waterfall.mp4").trim(0, 1).loop(3)
```

## Effects

The next seven methods change a clip's picture: `lens`, `blur`, `levels`, `noise`, `fractal`, `roughen` and `displace`. They work on video, image, text, caption, color, rect, line, path, star and a [merged group](arranging.html#merge).

- They run in the order you write them, after the colour methods, on the clip's own picture before it is placed and turned.
- Calling one twice applies it twice: `.blur(4).blur(4)` is blurrier than `.blur(4)`.
- Sizes are in pixels of the finished video. An export at a bigger size, or a smaller preview, scales them to match.
- An effect stays inside the clip's own picture. Text and shapes are only as big as they look, so a blur or a wobble stops in a hard line at their box. Put them in a merged `stack` to give the effect the whole frame: `stack(text("glow")).merge().blur(10)`.
- On a `stack` or `cat` that is not merged, each clip inside gets the effect on its own.
- Values marked "takes keys" also take [keys](motion.html#keys) or a [function of time](motion.html#functions-of-time). The others take a plain number.
- A number outside an effect's range is brought to the nearest value inside it, and the status bar says so. Keys and functions of time for `lens` and `blur` are held at the top of their range the same way, and for `lens` at the bottom too.

## lens

Bends the picture as a wide lens would. The number is the lens's field of view in degrees: how wide an angle it sees.

- A positive number curves the picture into a barrel, like a fisheye lens. It shrinks toward the middle, more at the edges, and the corners turn see-through.
- A negative number pinches the other way: the edges stretch outward past the frame.

Range: -170 to 170, 0 changes nothing. 30 is gentle, 90 strong. Takes keys.

```origami
video("clips/waterfall.mp4").trim(0, 3).lens(keys([0, 0], [3, 90]))
```

## blur

Softens the picture. The number is the radius in pixels: how far each pixel spreads. The clip's own edges blur too and turn see-through, so what is behind it shows at the border.

Range: 0 to 16384, 0 changes nothing. 2 to 30 is typical. Takes keys.

While the preview plays, a clip drawn at half its largest size or smaller is blurred at about the size it is drawn, which is quicker and very slightly different. A paused frame and the export are blurred exactly.

```origami
video("clips/waterfall.mp4").trim(0, 3).blur(keys([0, 0], [3, 20]))
```

## levels

Stretches the tones between two points, `black` and `white`, each a share from 0 to 1. Everything at or below `black` turns black, everything at or above `white` turns white, and the rest is spread evenly between. Moving them toward each other adds contrast. `white` must be above `black`: one at or below it is raised to just above it.

Range: black and white 0 to 1, white above black. Both are needed.

```origami
video("clips/waterfall.mp4").trim(0, 3).levels(0.2, 0.8)
```

A third argument, `"alpha"`, does the same to how solid the picture is instead of its colours. After a blur this turns soft edges back into clean, rounded ones, so shapes that come close melt into one:

```origami
settings({ size: [640, 360] })
const drops = stack(
  rect(120, 120, { radius: 60 }).pos(keys([0, 0.15], [3, 0.42]), 0.33),
  rect(120, 120, { radius: 60 }).pos(keys([0, 0.67], [3, 0.4]), 0.33),
).merge()
stack(
  color("#203040").for(3),
  drops.for(3).blur(16).levels(0.45, 0.55, "alpha"),
)
```

## noise

Adds grain: each pixel gets lighter or darker by a random amount, the same for red, green and blue. The first number is the strength. The second, the seed, picks the random pattern.

With a fixed seed the grain stands still, like dust on the lens. To change it every frame, like film, give the seed a function of time: at 30 frames a second, `t => t * 30` gives each frame a new seed.

Range: amount 0 to 1, about 0.05 to 0.2 for grain. Seed: default 0, takes keys, rounded down to a whole number.

```origami
video("clips/waterfall.mp4").trim(0, 3).noise(0.12, t => t * 30)
```

## fractal

Replaces the picture's colours with soft grey clouds, made of noise at several sizes. The clip keeps its shape: text stays text, filled with clouds. It is meant as a texture: blend it with `"multiply"`, or use it as a `"luma"` [matte](arranging.html#matte).

| Option | What it does | Default |
|---|---|---|
| `scale` | the size of the biggest clouds, in pixels. 1 or more | 100 |
| `seed` | picks the pattern. Takes keys, rounded down to a whole number, so the clouds jump to a new pattern rather than drift | 0 |

```origami
stack(
  video("clips/waterfall.mp4").trim(0, 3),
  color("#ffffff").for(3).fractal({ scale: 200 }).blend("multiply"),
)
```

## roughen

Eats into the picture's edges with a ragged line, like torn paper or ink. The edges are the outline of text and shapes, and the border of a video or image.

| Option | What it does | Default |
|---|---|---|
| `border` | how far into the picture the roughness reaches, in pixels. 0 or more | 8 |
| `scale` | the size of the bumps: 100 is about 10 pixels, bigger is coarser. 1 or more | 100 |
| `sharpness` | how crisp the torn edge is: 0 is a soft fade with no bumps, 3 to 5 is crisp. 0 or more | 1 |
| `seed` | picks the pattern. Takes keys, rounded down to a whole number | 0 |

```origami
settings({ size: [640, 360] })
stack(
  color("#f0e8d8").for(3),
  text("rough", { size: 140, color: "#c03030" }).for(3).roughen({ border: 6, scale: 40 }),
)
```

## displace

Pushes every pixel a short way in a direction that changes smoothly across the picture, so it ripples like heat haze or water.

| Option | What it does | Default |
|---|---|---|
| `amount` | how far pixels move, up to this many pixels each way. Takes keys | 50 |
| `size` | the size of the ripples, in pixels. 1 or more | 100 |
| `seed` | picks the pattern. Takes keys, rounded down to a whole number. Change it over time to make the ripples move | 0 |

```origami
settings({ size: [640, 360] })
stack(
  color("#203040").for(3),
  text("wobble", { size: 120 }).for(3)
    .displace({ amount: keys([0, 0], [3, 12]), size: 40, seed: t => t * 12 }),
)
```
