# Motion

Make a clip's position, size, turn or opacity change over time, or follow another clip. Write it in the script, or drag keys in the Motion tab.

## keys

Animates a value. Each key is `[time, value, ease]`. The ease is optional.

```origami
settings({ size: [640, 360] })
text("hello", { size: 96 }).for(3)
  .pos(keys([0, 0.05], [1.5, 0.55, "overshootOut"]), null)
  .opacity(keys([0, 0], ["30%", 1], [-0.5, 1], ["100%", 0]))
```

- Time is seconds from the clip's start (`1.5`), seconds before its end (`-0.5`), or a share of its length (`"30%"`).
- `scale`, `pos`, `opacity` and `rotate` take keys on every clip with a picture. `rotate` is in degrees, clockwise.
- Write keys in time order. Before the first key the value is the first key's; after the last, the last key's.
- `scale` or `opacity` written twice multiplies. `pos`, `rotate`, `shown`, `depth`, `rotateX` and `rotateY` written twice replaces.

## Eases

The ease on a key shapes the move into that key. The first key's ease does nothing.

| Ease | Move |
|---|---|
| `"linear"` | steady. The default |
| `"step"` | holds, then jumps at the key |
| `"slowIn"` | starts slow |
| `"slowOut"` | ends slow |
| `"slowInSlowOut"` | starts and ends slow |
| `"smooth"` | starts and ends slow, and where the next key is smooth too, keeps moving through the key instead of stopping at it. It can swing a little past a key on the way through |
| `"springOut"` | overshoots and wobbles to rest |
| `"overshootOut"` | goes past once, then back |
| `"bounceOut"` | bounces at the end |
| `bezier(0.3, 0, 0.6, 1)` | your own curve, as in CSS `cubic-bezier`. Not quoted |

## Functions of time

Anything that takes keys also takes a function `(t, d, T) => number`: `t` is seconds into the clip, `d` the clip's length, `T` the time on the timeline.

```origami
settings({ size: [640, 360] })
text("spin", { size: 96 }).for(3).rotate(t => t * 120)
```

`delay(value, seconds)` starts keys or a function later: `delay(keys([0, 0], [0.5, 1]), 1)`. Until then keys hold their first value and a function holds the number it gives at time 0.

A `keys` value can be read in a function: `k(t, d)` is its value `t` seconds into a clip `d` seconds long. `k(t)` will do when no key's time is from the end or a share.

A function of time should give the same number whenever it is asked about the same moment. Origami works these functions out on every core at once, not frame after frame. When a function shared by several clips gives them the same numbers, it is worked out once.

- A function that uses `Math.random()` or `Date.now()` still works, and gives each clip its own numbers.
- A function that counts its calls, or reads the clock another way such as `new Date()`, is checked at a few moments only. Origami asks about those moments twice. When the two numbers differ, it works the whole script out on one core, in order, which takes longer.
- A change between the checked moments can be missed, so clips sharing such a function can get the same numbers.

## shown

Shows the first part of a text, a caption or a [path](video.html#path) with a `width`, as a share from 0 to 1. It works on no other clip. Keys on it type out the letters, or draw the line on.

```origami
settings({ size: [640, 360] })
text("typing...", { size: 72 }).for(3).shown(keys([0, 0], ["80%", 1]))
```

On text wrapped by a `width`, every row is in its place from the start and the letters appear in reading order, so no word jumps to the next row while it is typed out.

## each

Text and captions only. Animates every `"char"`, `"word"` or `"line"` on its own. The function gets the part's number `i` and the count `n`, and returns any of `opacity`, `x`, `y`, `scale`, `rotate`.

```origami
settings({ size: [640, 360] })
text("one by one", { size: 72 }).for(3)
  .each("char", (i, n) => ({
    opacity: delay(keys([0, 0], [0.3, 1]), i * 0.08),
    y: delay(keys([0, 0.05], [0.3, 0, "slowOut"]), i * 0.08),
  }))
```

`x` and `y` move the part by fractions of the frame. `scale` and `rotate` turn it around its own centre. Each value is a number, keys or a function.

Calls of `each` stack, in any order: a letter takes every part it is in, the smallest first, each turning and scaling it around that part's own centre, with `x`, `y` and `rotate` added and `scale` and `opacity` multiplied. So `.each("word", ...)` can move the words while `.each("char", ...)` fades their letters.

`"line"` means a line you typed, ended with `\n`. The rows that a `width` wraps a long line into are not parts of their own: they move together as one line.

## Connections

A property can follow another clip's. Write the clip's name and the property. `clips/waterfall.mp4` stands for a video of your own.

```origami
const title = text("yosemite", { size: 72 }).for(4)
  .pos(keys([0, 0.05], [4, 0.4, "slowInSlowOut"]), 0.2)
const tag = text("follows", { size: 32 })
  .pos(title.pos.x, add(title.pos.y, 0.3))
  .opacity(title.opacity)
stack(video("clips/waterfall.mp4").trim(0, 4), title, tag)
```

- `title.pos`, `title.pos.x`, `title.pos.y`, `title.scale`, `title.rotate` and `title.opacity` can be followed, and in [3D](space.html) `title.depth`, `title.rotateX` and `title.rotateY`. `.pos(title.pos)` follows both axes.
- `add(value, number)` adds an offset. `mul(value, number)` multiplies.
- `delay(title.scale, 0.5)` follows half a second behind, like After Effects' `valueAtTime(time - 0.5)`. Before title starts it gives title's first value, and after title ends its last, as every follow does. Put `delay` innermost, as in `add(delay(title.scale, 0.5), 0.1)`: around `add` or `mul` it holds the value from the follower's start, as it does for a function.
- A followed value cannot be read inside a function: use `add`, `mul` and `delay` on it.
- The followed clip must be defined above, with `const`, `let` or `var`. It cannot be a group. Inside `each`, follow through `add`, `mul` or `delay`, like `opacity: delay(title.opacity, i * 0.1)`. On its own, a followed value is refused there.
- The value is read at the same moment on the timeline, not on each clip's own clock.
- `title.pos` is the point title's `pos` places: its middle when it is `.centered()`, else its top-left corner. The follower puts its own middle or corner there, so two centered clips sit on each other. A clip with no `pos` gives that point where it sits.
- A followed function of time is worked out once and shared by every clip that follows it, so one that uses `Math.random()` gives all its followers the same numbers. The same goes for a [parent](space.html#parent)'s.

## Motion tab

The Motion tab sits beside Timeline in the timeline bar. Every clip is a row with a bar across its time. Click a clip, or its arrow, to open its properties. The bars show when a clip plays; move and trim clips in Timeline. Every change rewrites the script, and cmd+z undoes one whole drag.

| Clip | Rows |
|---|---|
| Video, image, colour, path, star | pos x, pos y, depth, scale, rotate, opacity |
| Text, caption | the same, plus shown, size, color, font, background |
| Rect | the same as video, plus width, height, radius, color |
| Line | the same as video, plus width, color |
| Camera, light | pos x, pos y, depth, rotate |

A clip that is in [3D](space.html) also has rotate x and rotate y. Giving any clip a depth puts it in 3D.

Each row has a dot for connections, the name, the value and a key diamond.

- Drag a number sideways to change it, or click it and type a new one. Enter, Tab or a click elsewhere sets it, and Esc leaves it as it was. With keys, that sets the key at the playhead, or adds one.
- Click the diamond to add or remove a key at the playhead. Filled means animated. Removing the last key leaves a plain number. size, width, height and radius take no keys.
- Keys show as diamonds on the row. Click one to jump to it and open a box with its time, value and ease. Drag it sideways to move it. It snaps to frames, keeps how its time is written, and never passes its neighbours. Delete removes it.
- color and background open the colour control. font opens the [font list](editor.html#fonts): the font files next to the script or in `fonts/`, and every font installed on this Mac.
- A value that is a function, a variable, or written twice shows `code` and cannot be dragged.
- Of a clip the script uses several times, such as `s` in `stack(s, s.at(3))`, the rows show and change the copy you opened: a turn of the second one becomes `s.at(3).rotate(20)`. `size`, `width`, `height`, `radius`, `color`, `background` and `font` are written once for all copies, so a change there changes them all. So does a change to a `scale` or `opacity` with keys where the clip is made, and any change to clips that a loop or a `map` makes. When the place where a copy is used, or a group around it, sets the same thing again, nothing changes and the status bar says why.
- Scroll over the names to scroll the rows. Scroll over the keys, or use the slider at the bottom, to zoom.

## Graph Editor

Open it with the switch at the bottom of the Motion tab. It draws the selected clip's animated and connected properties as curves on one graph.

- Drag a key sideways for time, up and down for value.
- A selected key with a `linear` or `bezier` ease shows handles. Dragging one writes `bezier(...)` into the ease. Pick `bezier` in the key's box to turn a named ease into one you can bend.

## Connect by drag

Drag a row's dot onto another clip's row to make it follow that row. Rows it cannot follow fade while you drag. Or click the dot to pick from a list of the named clips above.

A connected row shows a chip such as `← title.pos y`. Click it to go to the source, break the link, or add an offset or multiplier. Breaking writes the current value back as a plain number. Drag the offset sideways to change it.

## Graph tab

Shows what follows what. One box per clip lists its animated, connected and followed properties. A line runs from each source to its follower, one column to the right. Click a box to select the clip and jump to its line. Nothing can be changed here.

## Drag in the preview

Click text, a shape (`rect`, `line`, `path` or `star`), or a video or image that is scaled or placed, to select it. Drag it to move it. A clip in [3D](space.html) is selected and outlined the same way but cannot be dragged.

- With no keys, the drag rewrites `.pos(x, y)`. With keys, it sets the key at the playhead, or adds one. Each axis counts for itself: when only x has keys, the drag adds a key for x, and y moves for the whole clip. A connected axis stays as it is.
- Of a clip the script uses several times, such as a pasted `s` in `stack(s, s.at(3))`, only the one you drag moves: its place is written where it is used, `s.at(3).pos(0.4, 0.2)`. Clips that a loop or a `map` makes have one place in the script and move together. When a group around the clip sets its position, or lines were added in the code and not saved, nothing moves and the status bar says why.
- The selected clip shows a thin box. When its position has keys, a dotted line shows its path, with a dot for each key.
- A clip with an animated scale and no position grows from its middle. Its first drag also writes `.centered()`, so it still does. It does not when another clip follows its position.

### Resize by a corner

A selected text, caption, image, video or shape has a small square on each corner of its box. Drag one to make the clip bigger or smaller in proportion. The opposite corner stays where it is.

- Text and captions change their `size`, so the letters stay sharp. Text that wraps changes its `width` too when the words would otherwise break differently. Everything else changes its `scale`. The position is rewritten when the opposite corner needs it.
- With keys on the scale or the position, the drag sets the key at the playhead, or adds one. Text is the exception: its `size` takes no keys and changes for the whole clip. To make a title grow, set keys on its scale in the [Motion tab](#motion-tab).
- Of a clip the script uses several times, such as `s` in `stack(s, s.at(3))`, only the one you drag changes: its scale is written where it is used, `s.scale(1.2)`.
- The squares are grey when the size or scale is a variable, a sum, a function or connected, when a text is used several times, as its size is written once for all of them, and when one line makes several clips in a loop or a `map`. Dragging one then changes nothing, and the status bar says why. The same happens when a group around the clip sets its position and the opposite corner would move.
- A clip in [3D](space.html), one inside a merged group, a playing video and full screen show no squares.
