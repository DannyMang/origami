# Color

These methods grade a clip's colours: `clip.exposure(-1).saturation(80)`. A value holds for the whole clip: none of them take keys.

Names, ranges and defaults follow Lumetri Color. The maths is Origami's own, so a value will not look exactly as it does in Premiere. Preview and export use the same numbers. The [Adjust tab](editor.html#adjust) has sliders for the most used ones, and Hold to see before shows the clip without them.

- The steps always run in this order, whatever the order in the script: `inputLut`, basic sliders (`temperature` to `blacks`), `look`, creative sliders (`fadedFilm` to `tintBalance`), curves, wheels, `hslSecondary`, `duotone`, `vignette`.
- Calling a method again replaces its earlier value.
- A number outside a method's range is brought to the nearest value inside it, and the status bar says so. Hues are angles and are not held.
- On a `stack` or `cat`, a method applies to every clip inside, or to the whole picture once the group is [merged](arranging.html#merge).

## temperature

Cooler (negative, blue) or warmer (positive, orange).

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).temperature(-40)
```

## tint

Green (negative) or magenta (positive).

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).tint(-40)
```

## saturation

Overall colour strength. 0 is black and white.

Range: 0 to 200, default 100.

```origami
video("clips/waterfall.mp4").trim(0, 2).saturation(40)
```

## exposure

Overall brightness, in stops.

Range: -5 to 5, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).exposure(-1)
```

## contrast

Pushes tones away from mid grey (positive) or toward it (negative).

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).contrast(-60)
```

## highlights

Brightens or darkens bright areas.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).highlights(-80)
```

## shadows

Brightens or darkens dark areas.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).shadows(80)
```

## whites

Raises or lowers the white end: the brighter a tone, the more it moves.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).whites(-60)
```

## blacks

Raises or lowers the black end: the darker a tone, the more it moves.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).blacks(60)
```

## look

Applies a look from a `.cube` file. The second number is the intensity. A name with no folder or extension is `name.cube` next to the script, then a look from an installed Premiere Pro. A `.cube` file whose domain is not 0 to 1 is an error.

Range: intensity 0 to 200, default 100.

```origami
video("clips/waterfall.mp4").trim(0, 2).look("looks/teal-orange.cube", 150)
```

```js
clip.look("Kodak 5205 Fuji 3510 (by Adobe)", 80)
```

## inputLut

Applies a technical LUT, such as one that turns a camera's log footage into normal colours, before every other colour step. It finds `.cube` files the same way as [look](#look).

```origami
video("clips/waterfall.mp4").trim(0, 2).inputLut("looks/gamma.cube")
```

## fadedFilm

Lifts blacks and lowers whites.

Range: 0 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).fadedFilm(80)
```

## sharpen

Not built yet: accepted, changes nothing. Meant to sharpen (positive) or soften (negative).

Range: -100 to 100, default 0.

```js
clip.sharpen(15)
```

## vibrance

Saturation that favours dull colours.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).vibrance(-80)
```

## shadowTint

Tints the shadows. Hue in degrees, amount 0 to 1.

Range: hue 0 to 360, amount 0 to 1. Both default to 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).shadowTint({ hue: 210, amount: 0.8 })
```

## highlightTint

Tints the highlights. Hue in degrees, amount 0 to 1.

Range: hue 0 to 360, amount 0 to 1. Both default to 0.

```origami
video("clips/waterfall.mp4").trim(0, 2).highlightTint({ hue: 40, amount: 0.8 })
```

## tintBalance

Moves the split between shadow tint and highlight tint. Positive gives the highlight tint more room.

Range: -100 to 100, default 0.

```origami
video("clips/waterfall.mp4").trim(0, 2)
  .shadowTint({ hue: 210, amount: 0.8 })
  .highlightTint({ hue: 40, amount: 0.8 })
  .tintBalance(-80)
```

## curve

Bends the tones with a curve through a list of points. The first value is the channel: `"luma"` (brightness), `"red"`, `"green"` or `"blue"`, with one curve each. Points are `[input, output]` from 0 to 1.

```origami
video("clips/waterfall.mp4").trim(0, 2)
  .curve("luma", [[0, 0], [0.5, 0.7], [1, 1]])
  .curve("red", [[0, 0], [0.5, 0.3], [1, 1]])
```

## hueVsSat

Changes saturation for a range of hues. Points are `[hue, change]`. Hue runs from 0 to 1: red is 0, green 0.33, blue 0.67. A change of 0 leaves the colour as it is, -1 removes it and 1 doubles its strength.

```origami
video("clips/waterfall.mp4").trim(0, 2).hueVsSat([[0.2, 0], [0.33, -1], [0.45, 0]])
```

## hueVsHue

Shifts a range of hues to another hue. Points are `[hue, change]`, with hue as in [hueVsSat](#huevssat). A change of 1 is a full turn round the colour wheel.

```origami
video("clips/waterfall.mp4").trim(0, 2).hueVsHue([[0.2, 0], [0.33, 0.3], [0.45, 0]])
```

## hueVsLuma

Changes brightness for a range of hues. Points are `[hue, change]`, with hue as in [hueVsSat](#huevssat). Positive is brighter, and strong colours change more than dull ones.

```origami
video("clips/waterfall.mp4").trim(0, 2).hueVsLuma([[0.2, 0], [0.33, -0.4], [0.45, 0]])
```

## lumaVsSat

Changes saturation by brightness. Points are `[brightness, change]`: brightness runs from 0, black, to 1, white, and a change of -1 removes the colour.

```origami
video("clips/waterfall.mp4").trim(0, 2).lumaVsSat([[0.4, 0], [0.7, -1]])
```

## satVsSat

Changes saturation by how saturated a colour already is. Points are `[saturation, change]`: saturation runs from 0, grey, to 1, vivid, and a change of -1 removes the colour.

```origami
video("clips/waterfall.mp4").trim(0, 2).satVsSat([[0.5, -1], [0.9, 0]])
```

## wheel

Pushes the `"shadows"`, `"midtones"` or `"highlights"` toward a hue, and makes them brighter or darker with `luma`. One wheel for each of the three.

Range: hue 0 to 360, amount 0 to 1, luma -1 to 1. All default to 0.

```origami
video("clips/waterfall.mp4").trim(0, 2)
  .wheel("shadows", { hue: 210, amount: 0.6, luma: -0.1 })
  .wheel("highlights", { hue: 40, amount: 0.4, luma: 0.1 })
```

## hslSecondary

Changes one colour only, such as the green of leaves.

| Option | What it takes |
|---|---|
| `key` | the colour to change. `color` is a hex colour, `range` how far from it still counts, 0 to 100 (default 20), and `soft` how gradually the change fades out past that, 0 to 100 (default 10) |
| `correction` | how to change it: `exposure`, `temperature`, `tint`, `contrast` and `saturation`, with the same ranges and defaults as the methods above |
| `refine` | `denoise` and `blur`. Not built yet: accepted, changes nothing. The same goes for `sharpen` in `correction` |

```origami
video("clips/waterfall.mp4").trim(0, 2).hslSecondary({
  key: { color: "#30e030", range: 20, soft: 10 },
  refine: { denoise: 10, blur: 4 },
  correction: { temperature: -10, saturation: 0 },
})
```

## duotone

Repaints the picture in two hex colours by brightness: black becomes the first colour, white the second, and every tone between is a mix of the two. Click either colour in the script to pick it on the colour wheel.

```origami
video("clips/waterfall.mp4").trim(0, 2).duotone("#1d2b64", "#f8cdda")
```

## vignette

Darkens or lightens the edges.

| Option | What it does | Range | Default |
|---|---|---|---|
| `amount` | negative darkens, positive lightens | -3 to 3 | 0 |
| `midpoint` | how far from the middle it starts: higher leaves more of the picture clear | 0 to 100 | 50 |
| `roundness` | below 0 is boxier, 0 an oval that fits the frame, 100 a circle | -100 to 100 | 0 |
| `feather` | how soft the border is: 0 is a hard edge | 0 to 100 | 50 |

```origami
video("clips/waterfall.mp4").trim(0, 2).vignette({ amount: -2.5, midpoint: 40, roundness: 0, feather: 40 })
```

## Not built

These are accepted but do not change the picture yet: `sharpen`, and `refine` and `correction.sharpen` in `hslSecondary`.

HDR controls, Color Match, Auto, the Settings tab, and exporting a grade as a LUT do not exist.
