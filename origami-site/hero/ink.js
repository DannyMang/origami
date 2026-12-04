settings({ fps: 30, size: [1280, 720] })

const len = 4
const clip = video("carve.mp4").trim(0, len)
const grey = clip.duotone("#000000", "#ffffff")
const ink = "#15101c"

let seed = 11
function rand() {
  seed = (seed * 16807) % 2147483647
  return seed / 2147483647
}

function hatch(gap, lean, width) {
  const points = []
  let down = true
  for (let x = -0.7; x < 1.7; x += gap) {
    for (let k = 0; k <= 4; k++) {
      const step = down ? k : 4 - k
      points.push([x + lean * step / 4 + (rand() - 0.5) * gap * 0.5, -0.06 + 1.12 * step / 4])
    }
    down = !down
  }
  return path(points, { color: ink, width }).for(len)
}

function flat(hex, matte, mode) {
  return color(hex).for(len).matte(matte, mode)
}

const solid = grey.blur(1.5).levels(0.27, 0.3)
const dark = grey.blur(2).levels(0.4, 0.43)
const mid = grey.blur(2).levels(0.55, 0.58)
const edge = grey.blur(3).levels(0.62, 0.63)
const orange = clip
  .saturation(200)
  .curve("green", [[0, 0], [1, 0]])
  .curve("blue", [[0, 1], [1, 0]])
  .duotone("#000000", "#ffffff")
const board = orange.blur(2).levels(0.24, 0.26)
const rim = orange.blur(6).levels(0.2, 0.21)

stack(
  color("#f4ecd9").for(len),
  flat(ink, edge, "lumaInverted"),
  flat("#35c9e8", mid, "lumaInverted"),
  flat(ink, rim, "luma"),
  flat("#ff2d4a", board, "luma"),
  hatch(0.011, 0.5, 1.6).matte(mid, "lumaInverted"),
  hatch(0.013, -0.5, 1.8).matte(dark, "lumaInverted"),
  flat(ink, solid, "lumaInverted"),
).merge().displace({ amount: 3, size: 26, seed: (t) => t * 12 }).scale(1.03).fps(12)
