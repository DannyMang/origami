settings({ fps: 30, size: [1280, 720] })

const W = 1280
const H = 720
const len = 4
const src = video("carve.mp4").trim(4, 4 + len)
const paper = "#f2ead8"

function channel(keep, weight) {
  let clip = src
  for (const name of ["red", "green", "blue"]) {
    if (name !== keep) clip = clip.curve(name, [[0, 0], [1, 0]])
  }
  return clip.duotone("#000000", "#ffffff").levels(0, weight)
}

function dots(pitch, angle) {
  const a = angle * Math.PI / 180
  const dx = Math.cos(a)
  const dy = Math.sin(a)
  const count = Math.ceil(1500 / pitch)
  const points = []
  for (let i = 0; i < count; i++) {
    const off = (i - count / 2) * pitch
    const x = W / 2 - dy * off
    const y = H / 2 + dx * off
    const ends = [[(x - dx * 800) / W, (y - dy * 800) / H], [(x + dx * 800) / W, (y + dy * 800) / H]]
    points.push(...(i % 2 ? ends.reverse() : ends))
  }
  const beads = path(points, { color: "#ffffff", width: pitch / 2, dash: [pitch / 2, pitch / 2] })
  const soft = stack(color("#000000"), beads).merge().blur(pitch * 0.2).levels(0.14, 0.4)
  return stack(soft, color("#ffffff").opacity(0.16)).merge()
}

const margin = [
  rect(W, 28, { color: "#ffffff" }).pos(0, 0),
  rect(W, 28, { color: "#ffffff" }).pos(0, 1 - 28 / H),
  rect(28, H, { color: "#ffffff" }).pos(0, 0),
  rect(28, H, { color: "#ffffff" }).pos(1 - 28 / W, 0),
]

const edge = [
  rect(W, 12, { color: paper }).pos(0, 0),
  rect(W, 12, { color: paper }).pos(0, 1 - 12 / H),
  rect(12, H, { color: paper }).pos(0, 0),
  rect(12, H, { color: paper }).pos(1 - 12 / W, 0),
]

function slip(base, wobble, phase) {
  return (t) => base + wobble * Math.sin(Math.floor(t * 12) * 2.4 + phase)
}

function plate(ink, tone, cut, x, y, phase) {
  const stencil = stack(tone, ...margin).merge().levels(cut, cut + 0.04)
    .pos(slip(x, 0.0012, phase), slip(y, 0.0016, phase + 2))
  return color(ink).for(len).matte(stencil, "lumaInverted").blend("multiply")
}

function screened(keep, weight, pitch, angle) {
  return stack(channel(keep, weight), dots(pitch, angle).blend("multiply")).merge()
}

const black = src.duotone("#000000", "#ffffff").curve("luma", [[0, 0], [0.12, 0.1], [0.2, 0.9], [1, 1]])

stack(
  color(paper).for(len),
  plate("#ffe100", screened("blue", 0.0722, 8, 0), 0.14, 0.002, 0.006, 0),
  plate("#ff2f92", screened("green", 0.7152, 8, 75), 0.17, 0.006, -0.004, 1),
  plate("#00a5e3", screened("red", 0.2126, 8, 15), 0.2, -0.006, 0.003, 2),
  plate("#1b1722", black, 0.5, -0.001, -0.002, 3),
  color("#ffffff").for(len).fractal({ scale: 500, seed: 3 }).levels(0.1, 0.6).opacity(0.1).blend("multiply"),
  ...edge,
).merge().noise(0.07, (t) => t * 12)
