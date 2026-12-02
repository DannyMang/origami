# 3D

Clips stay flat pictures, but they can sit at different distances, tip over, and be looked at through a camera. The model follows After Effects' 3D layers.

## depth

Puts a clip in 3D, a number of frame widths behind the picture plane. Negative is nearer.

```origami
settings({ size: [640, 360] })
stack(
  color("#f4f1ea"),
  text("far", { size: 90, color: "#1f1f1f" }).pos(0.55, 0.32).depth(1.2),
  text("near", { size: 90, color: "#ff5a36" }).pos(0.08, 0.32)
    .depth(keys([0, 1.2], [3, -0.4, "slowInSlowOut"])),
).for(3)
```

- At depth `0` a clip looks exactly as it does flat. Twice as far from the camera it is drawn half as big.
- Clips with a depth are drawn by how far they are from the camera, not in the order they are written. Where two cross, each shows in front where it is nearer. At the same distance the later one is on top.
- A clip without a depth is not moved by the camera. Written between clips that have one, it splits them: the clips before it are sorted among themselves, then it is drawn, then the clips after it.
- `depth` takes a number, a function of time, or keys, and can be [followed](motion.html#connections).

## rotateX, rotateY

Turn a clip out of the picture plane, in degrees, about its middle. `rotateX` tips it: negative lays it back like a floor. `rotateY` swings it like a door. `rotate` still turns it in its own plane.

```origami
settings({ size: [640, 360] })
stack(
  color("#f4f1ea"),
  rect(900, 900, { color: "#d8ccb4" }).pos(null, -0.45).depth(0.6).rotateX(-80),
  text("door", { size: 96, color: "#1f1f1f" }).rotateY(keys([0, -65], [3, 65, "slowInSlowOut"])),
).for(3)
```

Either one puts the clip at depth 0 when it has no depth. `rotate` is applied first, then `rotateY`, then `rotateX`.

## camera

`camera()` in the stack looks at the clips that have a depth. It takes `pos`, `depth`, `rotate`, `rotateX`, `rotateY` and `parent` like a clip, so it can move.

```origami
settings({ size: [640, 360] })
const word = (s, x, z) => text(s, { size: 90, color: "#1f1f1f" }).pos(x, 0.3).depth(z)
stack(
  color("#f4f1ea"),
  rect(1400, 1400, { color: "#d8ccb4" }).pos(null, -1.2).depth(0.8).rotateX(-90),
  word("one", 0.1, 0),
  word("two", 0.42, 0.7),
  word("three", 0.66, 1.4),
  camera({ lens: 28, aperture: 450 })
    .pos(keys([0, 0.3], [4, 0.75, "slowInSlowOut"]), 0.5)
    .depth(keys([0, -0.78], [4, 0.2, "slowInSlowOut"]))
    .rotateY(keys([0, 0], [4, 18, "slowInSlowOut"])),
).for(4)
```

| Option | Meaning | Default |
|---|---|---|
| `lens` | focal length in mm, on 36 mm film. Lower is wider, with stronger perspective | `50` |
| `aperture` | how far the lens is open, in After Effects' pixels for a 1920 wide composition. Higher blurs more of what is out of focus: 200 to 600 is a visible blur. `0` keeps everything sharp | `0` |
| `focus` | the distance from the camera that is sharp, in frame widths. Takes keys | `lens / 36` |

- A camera starts at depth `-lens / 36`, in the middle of the frame, where depth 0 fills the frame exactly. Its `pos` is the point it looks from.
- Without a camera, the picture is seen through a 50 mm lens from that same resting place.
- With several cameras, the last one in the stack that is running at that moment is used. `at` and `for` cut between them.
- The blur grows with distance from `focus`, so a floor is sharp where it crosses the focus distance and soft nearer and farther.
- The blur is as strong as After Effects makes it for the same lens, aperture and distances on a 1920 wide composition, and keeps its share of the frame at other sizes. It is square, like After Effects' default Fast Rectangle iris.

`aim(x, y, depth)` points the camera at a place, like the point of interest of a two-node camera in After Effects: x and y are shares of the frame, depth is in frame widths, and each takes a number, a function of time, keys or a [followed](motion.html#connections) value. The camera keeps that place in the middle of the frame wherever it moves, and its own rotations turn it from there.

```origami
settings({ size: [640, 360] })
const word = text("look", { size: 90, color: "#ff5a36" }).pos(0.62, 0.3).depth(0.9)
stack(
  color("#f4f1ea"),
  rect(1400, 1400, { color: "#d8ccb4" }).pos(null, -1.2).depth(0.8).rotateX(-90),
  text("here", { size: 90, color: "#1f1f1f" }).pos(0.1, 0.3),
  word,
  camera({ lens: 28 })
    .pos(keys([0, 0.2], [4, 0.9, "slowInSlowOut"]), 0.4)
    .aim(keys([0, 0.3], [4, 0.75, "slowInSlowOut"]), 0.45, keys([0, 0], [4, 0.9, "slowInSlowOut"])),
).for(4)
```

## parent

`clip.parent(other)` carries a clip along with another. `empty()` draws nothing and is made to be a parent.

```origami
settings({ size: [640, 360] })
const rig = empty()
  .pos(keys([0, 0.5], [3, 0.3, "slowInSlowOut"]), 0.5)
  .scale(keys([0, 1], [3, 1.6, "slowInSlowOut"]))
  .rotateY(keys([0, 0], [3, -30, "slowInSlowOut"]))
stack(
  color("#f4f1ea"),
  stack(
    text("I", { size: 90, color: "#ff5a36" }).pos(0.2, 0.3).depth(-0.1),
    text("like", { size: 90, color: "#1f1f1f" }).pos(0.35, 0.3).depth(0.4),
    text("this", { size: 90, color: "#ff5a36" }).pos(0.6, 0.3).depth(0.9),
  ).parent(rig),
).for(3)
```

- A child keeps its own place while the parent stays where it starts. When the parent moves, the child moves by the same amount.
- The parent's `scale`, `rotate`, `rotateX` and `rotateY` turn and scale the child about the point the parent is at. Its opacity is not passed on.
- A parent can have a parent. That is how to layer one move on top of another: animate each empty over its own stretch of time.
- On a stack, `parent` is given to every clip inside.
- An empty does not need to be in the stack. Left out, its keys run on the timeline's clock from 0.
- A clip with a parent is in 3D, at depth 0 unless it has a depth.

## Motion blur

`settings({ shutter: 180 })` blurs clips that have a depth by how they and the camera move during each frame. The number is the shutter angle in degrees: `180` is open for half the frame, `0` is off, up to `720`.

```origami
settings({ size: [640, 360], shutter: 180 })
stack(
  color("#f4f1ea"),
  text("whoosh", { size: 96, color: "#1f1f1f" })
    .pos(keys([0, -0.6], [1.5, 0.2, bezier(0.75, 0, 0.25, 1)]), 0.3)
    .rotateY(keys([0, 60], [1.5, 0, bezier(0.75, 0, 0.25, 1)])),
).for(2)
```

A clip without a depth is not blurred. Give it `.depth(0)` to blur it without changing how it looks.

## Views

When a script has a clip with a depth, the Program header shows a `camera` button. Clicking it steps through `free view`, `top`, `front` and `side`, then back to the camera. These views show only the clips that have a depth, each with an outline, and the camera as an orange wire frame. Drag in the free view to turn it. The export always uses the camera.

On the command line, `origami frame edit.js 1.5 out.png --view=top` writes one of these views; `free`, `front` and `side` work the same way.

## Smooth camera moves

A camera that eases to a stop at every key reads as stop, snap, stop. Three things make a move read as one motion:

- `"smooth"` on the keys carries the camera through the keys in between without stopping: `keys([0, 0.5], [1, 0.9, "smooth"], [2, 0.2, "smooth"], [3, 0.5, "smooth"])`.
- `settings({ shutter: 180 })` blurs each frame along the move, which hides the jump from one frame to the next.
- `settings({ fps: 60 })` halves each jump.

While it plays, is scrubbed or is stepped frame by frame, a scene with clips in 3D is previewed smaller and with fewer blur samples, as small as it takes to keep up, and is drawn again in full a moment after it stops. A preview quality set in `settings` is kept as it is.

## follow

`clip.follow(path, share)` puts a clip on a [path](video.html#path), a share of the way along its length: `0` is the start, `1` the end, and keys move it. The clip goes wherever the path is put, so a path laid down as a floor carries it across the floor. A camera that follows a path also turns to look where the path goes, standing upright on the path's face.

```origami
settings({ size: [640, 360], shutter: 180 })
const ground = empty().pos(0.5, 0.8).rotateX(-90)
const road = path([[0.5, 1.6], [0.2, 0.9], [0.75, 0.3], [0.35, -0.5], [0.6, -1.3]], { width: 40, color: "#2b2b2b", curve: true }).parent(ground)
stack(
  color("#9fd3ff"),
  rect(4000, 4000, { color: "#6fae5c" }).depth(0.001).parent(ground),
  road,
  text("go", { size: 80, color: "#ffffff" }).pos(0.95, 0.3).centered().depth(-0.12).rotateX(90).parent(ground),
  camera({ lens: 24 }).follow(road, keys([0, 0], [5, 0.9, "slowInSlowOut"])).depth(-0.08),
).for(5)
```

- `depth` after `follow` lifts the clip off the path's face: it is the depth before the path is turned, so on a floor a lower depth is higher up.
- The share is read on the timeline's clock. On a closed path it wraps, so `keys([0, 0], [4, 2])` goes round twice.
- A clip other than a camera rides the path by its middle and does not turn.
- The path's points must stay still.

## Following an After Effects tutorial

After Effects counts in pixels from the top left of the composition, and places a layer by its anchor point, which starts in its middle. To carry a 3D layer over, divide its position by the composition's width and height, its z by the width, and add `.centered()`:

```origami
settings({ size: [640, 360] })
// Position 1754.8, 540, -1512.5 and Y Rotation 59 in a 1920 x 1080 composition
stack(
  color("#d0312d"),
  text("THIS", { size: 130, color: "#ffffff" })
    .pos(1754.8 / 1920, 540 / 1080).centered().depth(-1512.5 / 1920).rotateY(59),
  camera({ lens: 36, aperture: 400, focus: 2025 / 1920 })
    .depth(keys([0, -1], [3, -3342 / 1920, "slowInSlowOut"]))
    .aim(keys([0, 0.5], [3, 2367 / 1920, "slowInSlowOut"]), 0.5, 0),
).for(3)
```

- X, Y and Z Rotation are `rotateX`, `rotateY` and `rotate`, with the same signs.
- A camera's Zoom in pixels is `lens * width / 36`, so a zoom of 1920 on a 1920 wide composition is `lens: 36`. Position, Point of Interest, Focus Distance and Aperture are `pos` and `depth`, `aim`, `focus` and `aperture`.
- A path pasted into a Position, with Auto-Orient along the path, is `follow`.
- A null object is an `empty()`. A layer with an anchor point moved off its middle, like a flap on a hinge, is a clip with a `parent` empty at the hinge.

## Limits

- Clips are flat. There are no lights, shadows or extruded text.
- A clip with a depth shows its outline in the preview when selected, but cannot be dragged there. Change its numbers in the script or the Motion tab.
- Text animated with `each` or `shown` is drawn at the frame's size before it is placed in 3D, so it is cut off where it would leave the frame flat, and gets soft when the camera is close.
- A merged stack is one flat picture. Give the merged stack a depth to place it; depths inside it are flattened.
