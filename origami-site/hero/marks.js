settings({ fps: 30, size: [1280, 720] })

const len = 4
const hold = 2 / 30
const clip = video("carve.mp4").trim(0, len)
const ink = "#120d1a"
const steps = [[0, 0.1], [0.29, 0.1], [0.31, 0.45], [0.59, 0.45], [0.61, 0.8], [0.84, 0.8], [0.86, 1], [1, 1]]

let seed = 5
function rand() {
  seed = (seed * 16807) % 2147483647
  return seed / 2147483647
}
function between(a, b) {
  return a + rand() * (b - a)
}

const ax = -0.927
const ay = 0.375
function along(x, y, u, v) {
  return [x + (u * ax - v * ay) * 9 / 16, y + u * ay + v * ax]
}

function streaks(count, hex) {
  const out = []
  for (let i = 0; i < count; i++) {
    const side = rand() < 0.5 ? -1 : 1
    const v = side * between(0.34, 0.75)
    const u = between(-1, 0.6)
    const long = between(0.25, 0.7)
    const thick = between(0.003, 0.012)
    out.push(path([
      along(0.55, 0.62, u, v - thick),
      along(0.55, 0.62, u, v + thick),
      along(0.55, 0.62, u + long, v),
    ], { color: hex }))
  }
  return out
}

function burst(x, y, reach, hex) {
  const points = []
  for (let i = 0; i < 26; i++) {
    const a = i / 26 * Math.PI * 2
    const r = i % 2 ? between(0.45, 0.6) * reach : between(0.8, 1.15) * reach
    points.push([x + r * Math.cos(a) * 9 / 16, y + r * Math.sin(a)])
  }
  return path(points, { color: hex })
}

function ticks(x, y, from, to, count) {
  const out = []
  for (let i = 0; i < count; i++) {
    const a = between(from, to)
    const near = between(0.05, 0.08)
    const far = near + between(0.03, 0.09)
    out.push(path([
      [x + near * Math.cos(a) * 9 / 16, y + near * Math.sin(a)],
      [x + far * Math.cos(a) * 9 / 16, y + far * Math.sin(a)],
    ], { color: ink, width: between(3, 7) }))
  }
  return out
}

function dots(x, y, spread, count) {
  const out = []
  for (let i = 0; i < count; i++) {
    const a = between(0, Math.PI * 2)
    const r = Math.sqrt(rand()) * spread
    const d = Math.round(between(8, 46) * (1 - r / spread * 0.7))
    const px = x + r * Math.cos(a) * 9 / 16
    const py = y + r * Math.sin(a)
    out.push(rect(d, d, { color: ink, radius: d / 2 }).pos(px - d / 2560, py - d / 1440))
  }
  return out
}

function drawing() {
  return stack(
    ...streaks(26, ink),
    ...streaks(12, "#19e3ff"),
    burst(0.2, 0.84, 0.3, ink),
    burst(0.2, 0.84, 0.25, "#ffe600"),
    ...dots(0.06, 0.6, 0.17, 26),
    ...dots(0.97, 0.2, 0.2, 30),
    ...dots(0.42, 0.98, 0.12, 16),
    ...ticks(0.9, 0.42, -1.6, 0.5, 9),
    ...ticks(0.2, 0.84, 1.2, 3.6, 8),
  ).for(hold)
}

const grey = clip.duotone("#000000", "#ffffff")
const orange = clip
  .saturation(200)
  .curve("green", [[0, 0], [1, 0]])
  .curve("blue", [[0, 1], [1, 0]])
  .duotone("#000000", "#ffffff")
const cool = clip
  .saturation(200)
  .curve("red", [[0, 1], [1, 0]])
  .curve("green", [[0, 0], [1, 0]])
  .duotone("#000000", "#ffffff")
const outer = orange.blur(8).levels(0.2, 0.21)
const inner = orange.blur(3).levels(0.24, 0.25)
const figure = cool.blur(3).levels(0.125, 0.14)
const bright = grey.blur(3).levels(0.7, 0.72)
const shade = grey.blur(2).levels(0.4, 0.43)
const deep = grey.blur(1.5).levels(0.25, 0.28)

function poster() {
  return stack(clip.saturation(190).blur(5))
    .merge()
    .curve("red", steps)
    .curve("green", steps)
    .curve("blue", steps)
}

function flat(hex, matte, mode) {
  return color(hex).for(len).matte(matte, mode)
}

function scribble(amount, offset) {
  return stack(flat(ink, outer, "luma"))
    .merge()
    .matte(inner, "lumaInverted")
    .displace({ amount, size: 60, seed: (t) => t * 15 + offset })
}

const picture = stack(
  color("#ffd6e6").for(len),
  flat("#ffffff", bright, "luma"),
  poster().matte(figure, "luma"),
  flat("#4b2bd6", shade, "lumaInverted"),
  poster().matte(inner, "luma"),
  flat(ink, deep, "lumaInverted"),
).merge().scale(1.02).fps(15)

stack(
  picture,
  cat(drawing(), drawing(), drawing()).merge().loop(20).matte(outer, "lumaInverted"),
  scribble(5, 0),
  scribble(9, 40),
)
