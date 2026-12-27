# 3D

Place clips at different distances, tip them over and look at them through a camera. The clips stay flat pictures, as After Effects' 3D layers do. A [model](#model) is the exception.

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

Positive `rotateY` brings the clip's right edge toward the camera and sends its left edge away. Positive `rotateX` brings its top edge toward the camera. `rotate` is clockwise, as on a flat clip.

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
| `focus` | the distance from the camera that is sharp, in frame widths. Takes [keys](motion.html#keys), or a value of another clip | `lens / 36` |

- A camera starts at depth `-lens / 36`, in the middle of the frame, where depth 0 fills the frame exactly. Its `pos` is the point it looks from.
- A camera turns the other way from what it sees. Positive `rotateY` turns it to look right, positive `rotateX` to look up, and positive `rotate` rolls it clockwise, which turns the picture counter-clockwise.
- Without a camera, the picture is seen through a 50 mm lens from that same resting place.
- With several cameras, the last one in the stack that is running at that moment is used. `at` and `for` cut between them.
- The blur grows with distance from `focus`, so a floor is sharp where it crosses the focus distance and soft nearer and farther.
- The blur is as strong as After Effects makes it for the same lens, aperture and distances on a 1920 wide composition, and keeps its share of the frame at other sizes. It is square, like After Effects' default Fast Rectangle iris.

`aim(x, y, depth)` points the camera at a place, like the point of interest of a two-node camera in After Effects: x and y are shares of the frame, depth is in frame widths, and each takes a number, a function of time, keys or a [followed](motion.html#connections) value. The camera keeps that place in the middle of the frame wherever it moves, and its own rotations turn it from there. A [parent](#parent) or a followed path carries the camera but not the place it aims at, which stays put.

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
- A camera or light with an [aim](#camera) is placed by its parent but not turned by it: it keeps looking at its aim.
- A parent can have a parent. That is how to layer one move on top of another: animate each empty over its own stretch of time.
- On a stack, `parent` is given to every clip inside.
- An empty does not need to be in the stack. Left out, its keys run on the timeline's clock from 0.
- A clip with a parent is in 3D, at depth 0 unless it has a depth.

## Mattes in 3D

A [matte](arranging.html#matte) is drawn where it is placed, in the frame, and cuts its clip there, inside the 3D sort and before a camera aperture's blur. It does not take the depth, parent or turns of the clip it cuts, so a flat matte on a turning clip cuts an upright shape that stays put in the frame. To cut a clip in 3D, place the matte the same way: the same parent, depth and turns.

```origami
settings({ size: [640, 360] })
const hinge = empty().pos(0.5, 0.5).rotateY(keys([0, -40], [3, 40, "slowInSlowOut"]))
stack(
  color("#203040"),
  rect(420, 260, { color: "#d8ccb4" }).parent(hinge)
    .matte(rect(120, 160).pos(0.62, 0.5).centered().parent(hinge), "alphaInverted"),
).for(3)
```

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

Within each frame, a turn sweeps its arc. Where `pos`, `depth`, `scale` or a rotation of the clip or the camera jumps, at a `step` key or in a function of time such as `t => t % 1`, a frame whose shutter is open across the jump shows the clip in both places. A model shows on one side of the jump, the one the middle of the frame is on.

These jumps are still blurred across:

- a `step` key on the clip's parent. A jump in a function of time on the parent is not
- any jump in a value that follows another clip, such as `a.pos.x`
- a function that jumps on more than a quarter of the clip's frames, uses `Math.random()` or `Date.now()`, or jumps less than twice as far as it moves in the frames beside the jump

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

`clip.follow(path, share)` puts a clip on a [path](video.html#path), a share of the way along its length: `0` is the start, `1` the end, and keys move it. The clip goes wherever the path is put, so a path laid down as a floor carries it across the floor. A camera that follows a path also turns to look where the path goes, standing upright on the path's face. Its own `rotateX`, `rotateY` and `rotate` tilt, pan and roll it from there.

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
- A clip other than a camera rides the path by its middle on the path's face, so on a floor it lies flat like the path, and `.rotateX(90)` after `follow` stands it up. It does not turn to look where the path goes.
- The path's points must stay still.
- A clip has a path or a parent, not both: the last one written holds it, with a note. To move the path and its clip together, parent the path: `road.parent(rig)`.

## model

`model("case.glb")` shows a 3D object from a glTF (`.glb`, `.gltf`), FBX (`.fbx`) or OBJ (`.obj`) file. It is a real 3D layer: it is sorted by distance among the clips in 3D, pixel by pixel, and takes the camera's depth of field and motion blur.

```js
stack(
  color("#f4f1ea"),
  model("case.glb", { light: "studio.exr" }).rotateY(keys([0, 0], [3, 360])),
  camera({ lens: 35 }).pos(keys([0, 0.3], [3, 0.7, "smooth"]), 0.5),
).for(3)
```

Whatever size the file was made at, a model starts out half the frame wide, in the middle of the frame, and turns about its own middle. `scale(2)` makes it fill the frame's width.

| Option | Meaning | Default |
|---|---|---|
| `unit` | keeps the model's real size instead: how many frame widths one metre of the model is. At `1`, a model one metre wide at depth 0 fills the frame's width | not set: the model is fitted |
| `light` | an HDR or EXR picture that lights the model from all around | a neutral studio light |
| `animation` | the name of the animation in the file to play, as in `{ animation: "Run" }` | the first animation in the file |

- Models are drawn by the 3D plugin, which is not part of Origami: get it in Settings, under Plugins. Without it the model does not show, and `origami render` and `origami frame` stop with `model() needs the 3D plugin: get it in Settings, under Plugins`. Origami needs no other app for it.
- The file is named with its extension, `model("case.glb")`, since the files beside it often share its name.
- A Blender scene is not read: `model("case.blend")` stops with `model() reads .glb, .gltf, .fbx and .obj files: export this one from Blender as glTF`. In Blender that is File, Export, glTF 2.0.
- Without `unit`, the model's longest side is half the frame's width at depth 0 and `pos` puts its middle. With `unit`, the model keeps the size it was made at, `pos` puts the origin of the file, and it turns about that origin. Use `unit` when several models must keep their sizes next to each other.
- `pos` is the middle of the frame when left out. `depth`, `scale`, `rotate`, `rotateX`, `rotateY` and `parent` move and turn the model like any clip, and the camera looks at it the same way. A model is at depth 0 unless it is given a depth.
- A file can hold several animations. The first one plays unless `animation` names another; a name the file does not have stops the model with the names it does have.
- A model lasts as long as it is told to, like an image, up to 250,000 frames, which is over two hours at 30 frames a second; a longer one is an error on its line. Its own animation plays from its start and holds on its last pose: `.trim(1)` starts one second in, `.trim(1, 4)` plays seconds 1 to 4, and `speed` plays it faster or slower.
- Every pixel of a model has its own distance from the camera. A clip with a depth can pass behind one part of the model and in front of another, and where it cuts through the model the two meet along the true line. Clips without a depth keep their place in the stack against the model, as against any clip in 3D.
- With an `aperture` on the camera, each part of the model is as soft as a flat clip at the same distance would be, and the blur spreads past the model's edge. Within one model, a blurred part in front spreads over a sharp part behind it, and a sharp part in front keeps a clean edge against a blurred part behind it.
- With `settings({ shutter: 180 })` the model is blurred by its own movement, the camera's and its own animation. The plugin draws that blur into the film, from as many moments within each frame as the movement needs, up to 63.
- Skinned characters and morph targets move. Glass and other see-through materials bend what is behind them, but only the model's own parts: a clip behind the model shows through unbent. Iridescent materials, like soap film or oil on water, show their colours.
- The plugin renders the whole clip into a film in the background, and Origami keeps it. Until the film is ready the preview shows a square outline as wide as the model will be: half the frame, or one metre with `unit`. `origami render` and `origami frame` wait for it, and an export's progress counts the model's frames first.
- The same shot is never rendered twice. Changing the camera, the model's place or turn, its length, its file or the `shutter` renders the whole clip again; changing its opacity, blend, colour or effects, the camera's `aperture` or `focus`, or the clips around it does not.
- Each film is kept with a second film of the model's distances, in `~/Library/Caches/Origami/3d`, up to 2 GB for both together. Past that, the films used longest ago are removed, never one the open script uses, and are rendered again if they are needed. Clearing the media cache in Settings removes them all.

Limits:

- At each pixel a model has one distance, that of its nearest surface. Seen through the model's own glass, a clip is sorted against the glass, not against the part behind it.
- A model's picture holds only what the camera sees. Where a blurred part in front has a soft edge, what shows through it is the part right beside that edge, not what is hidden behind it, and a blurred part behind does not spread out from under a sharp part in front.
- A model's motion blur is drawn by the plugin, around the middle of each frame. Clips around it are sorted against where the model is at that middle moment, so a clip that passes through a fast model has a harder edge there than between two flat clips.
- Files that need Draco, Meshopt, KTX2 or WebP textures are not read: export them without compression, with PNG or JPEG textures.
- In the `free`, `top`, `front` and `side` views a model shows as its outline only.

## light

`light()` in the stack lights the [models](#model) and throws shadows, like a light layer in After Effects. It is posed like a camera: `pos`, `depth`, `rotate`, `rotateX`, `rotateY`, `parent`, `aim` and keys all work, and it shines the way a camera at the same place would look.

```js
stack(
  color("#f4f1ea"),
  rect(1400, 1400, { color: "#d8ccb4" }).centered().pos(0.5, 0.8).rotateX(-80),
  model("case.glb").casts(),
  text("case", { size: 120 }).centered().pos(0.3, 0.4).depth(-0.2).casts(),
  light({ kind: "spot", cone: 60, shadow: true, diffusion: 4 }).pos(0.2, 0.1).depth(-1.2).aim(0.5, 0.5, 0),
).for(3)
```

| Option | Meaning | Default |
|---|---|---|
| `kind` | `"parallel"` shines one way from everywhere, like the sun. `"spot"` shines a cone from where it is. `"point"` shines all around from where it is | `"parallel"` |
| `color` | the colour of the light | `"#ffffff"` |
| `power` | how bright. At `1`, a parallel light square on to a white matte surface is about as bright as the studio light's main lamp | `1` |
| `cone` | how wide a spot's cone is, in degrees | `45` |
| `inner` | the part of a spot's cone that is fully bright, in degrees. The light fades from there to the edge of `cone` | not set: a narrow soft edge |
| `shadow` | whether the light throws shadows | `false` |
| `darkness` | how dark its shadows are, from `0` to `1` | `1` |
| `diffusion` | how soft the edge of its shadows is, in pixels at the timeline's size | `0` |

- A light starts in the middle of the frame at depth `-1`, shining straight into the picture. `rotateX(-45)` tips it to shine downward, `rotateY(30)` swings it to shine toward the right. For a parallel light only its direction matters.
- A spot and a point light are as bright as `power` says at the distance of the model's middle, and fall off with the square of the distance.
- A light shades models only. Clips that are flat pictures keep their own colours whatever the light, but shadows fall on them.
- With a light in the stack, a model's built-in studio light is dimmed to a soft fill. A `light` picture given to the model stays as it is.
- A light counts for a model when the two overlap in time, and lights it for the whole clip. Up to 8 lights are used, as in After Effects. Across a [dissolve](arranging.html#dissolve), a light inside the clip on one side does not count for a model on the other.
- Changing a light renders the models again, since their shading and shadow films change with it.

## Shadows

Shadows are off until a light is told to throw them and a clip is told to cast them, as in After Effects.

- `light({ shadow: true })` makes a light throw shadows. A point light cannot.
- `.casts()` makes a clip or a model cast shadows. `.casts("only")` hides the clip and keeps its shadow. `.casts(false)` turns it off again. A clip that casts is in 3D, at depth 0 unless it has a depth.
- Every clip with a depth and every model takes shadows. `.accepts(false)` stops that. `.accepts("only")` draws nothing of the clip but the shadows on it, a shadow catcher over whatever is behind.

Shadows go every way: a model on itself, a model on clips, clips on a model and clips on clips. A clip's shadow has the shape of what is drawn, so text casts letters and a picture with transparency casts its outline, lighter where the clip is see-through.

- On flat clips a shadow at full `darkness` is black. On a model a shadow takes away that light only, so the fill light and the other lights stay.
- A model's shadow on itself is drawn with the model, by the plugin. `.accepts(false)` on the model turns it off along with the shadows of other clips on it.
- See-through and glass parts of a model cast no shadow.
- A model's shadows come from a shadow film the plugin renders for each light, 1024 pixels square, kept with the model's film. With `unit`, a model whose animation carries it far outside the box it rests in can leave that film, and loses its shadow there.
- The picture a model lights with, given as its `light` option, casts no shadows.
- With motion blur, a model's shadow is the one from the middle of each frame.

## Cameras and lights from a model file

A glTF or FBX file can hold cameras and lights. `m.camera()` and `m.light()` take them out as ordinary camera and light clips that ride the model: wherever the model is put, turned or scaled, they stay where the file has them, and move as the file moves them.

```js
const room = model("room.glb").casts().for(4)
stack(color("#000000"), room, room.camera("Camera"), room.light("Sun", { shadow: true }), room.light("Spot")).for(4)
```

- `m.camera()` takes the first camera in the file, and `m.camera("Top")` the one of that name. The clip has the file's field of view as its lens. A name the file does not have stops the script with the names it has.
- `m.light()` and `m.light("Key")` do the same for lights, with the file's kind, colour, power, cone and inner cone. Its second argument takes the options of `light`, to turn on `shadow` or change anything the file says: `m.light("Key", { shadow: true, power: 2 })`.
- They are read from the file each time the script runs, so a camera moved in the file moves here too. After Effects copies them once.
- The camera and lights follow the animation that plays: the first in the file, or the one named in the model's `animation`. `trim` and `speed` on the model shift them with it.
- Cameras that look without perspective are left out.
- This needs the 3D plugin, like the model itself.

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

- Clips are flat. A [light](#light) shades models only, and there is no extruded text. A [model](#model) is the one thing with real depth.
- A clip with a depth shows its outline in the preview when selected, but cannot be dragged there. Change its numbers in the script or the Motion tab.
- Text animated with `each` or `shown` is drawn at the frame's size before it is placed in 3D, so it is cut off where it would leave the frame flat, and gets soft when the camera is close.
- A merged stack is one flat picture. Give the merged stack a depth to place it; depths inside it are flattened.
