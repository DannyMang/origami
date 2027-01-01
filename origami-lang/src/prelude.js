(() => {
  const T = t => typeof t === 'number' ? t : /^\s*-/.test(t) ? -T(String(t).replace('-', '')) : String(t).split(':').reduce((a, x) => a * 60 + +x, 0)
  const S = { fps: 30, size: null, preview: 'auto', proxy: true, shutter: 0 }
  let L = {}, F = new Map(), code = '', at = 0, N = 0, P = [], Q = new Map(), D = 0, W = [1, 1], note, nested = [0, 0]
  const M = new Map(), R = new Map(), V = new Map(), U = new Map(), reads = ['x', 'y', 'scale', 'rotate', 'opacity', 'depth', 'rotateX', 'rotateY'], even = n => Math.round(n / 2) * 2
  const digits = /^\d+$/, hue = /^#?([\da-f]{3,4}|[\da-f]{6}|[\da-f]{8})$/i, share = /^[\d.]+%$/, written = 'keys are written keys([0, 0], ["50%", 1], [-0.5, 0])', named = /(?:const|let|var)\s+(\w+)\s*=/, made = 'video sound image model text captions caption color', bare = 'keys rect line path star camera light empty add mul cat stack dissolve settings delay bezier'
  const DAY = 86400, aside = 2, run = Symbol(), calm = Symbol(), late = Symbol(), curved = Symbol(), wait = Symbol(), same = Symbol(), jump = Symbol(), between = Symbol(), rides = Symbol(), stands = Symbol(), owned = Symbol(), soft = Symbol()
  const lined = (say, n = at) => n ? `line ${n}: ${say}` : say
  const here = () => +(new Error().stack?.match(/script:(\d+):/)?.[1] ?? 0)
  const must = (ok, say) => { if (!ok) throw new Error(lined(say)) }
  const hint = (say, n) => { note ??= lined(say, n) }
  const fit = (k, v, lo = -Infinity, hi = Infinity, n, most = 'most it takes') => {
    const x = typeof v === 'number' ? Math.min(Math.max(v, lo), hi) : v
    if (x !== v) note ??= lined(`${k} ${v} is ${x > v ? 'raised' : 'lowered'} to ${x}, the ${x > v ? 'least it takes' : most}`, n)
    return x
  }
  const held = (k, v, lo, hi, most) => typeof v === 'function' ? Object.assign(v, { held: x => fit(k, x, lo, hi, v.line, most) }) : fit(k, v, lo, hi, at, most)
  const fin = (k, v, lo, hi, most) => {
    if (!Number.isFinite(v)) throw new Error(lined(`${k} takes a number`))
    return fit(k, v, lo, hi, at, most)
  }
  const opts = (k, o, names) => names.forEach(n => fin(`${k} ${n}`, o[n] ?? 0))
  const apiece = (c, k) => {
    const n = k[0]?.[1]?.length, one = j => `keys(${k.map(q => `[${[q[0], q[1][j], ...q.slice(2)].map(v => JSON.stringify(v)).join(', ')}]`).join(', ')})`
    const ok = (n === 2 || n === 3) && (c === 'pos' || c === 'aim') && k.every(q => Array.isArray(q?.[1]) && q[1].length === n && q[1].every(Number.isFinite) && typeof q[2] !== 'function')
    if (!ok) return `a key holds one number: ${written}`
    const ks = [...Array(n).keys()].map(one)
    return `a key holds one number, so ${n === 2 ? 'x and y' : 'x, y and depth'} take keys of their own: ${c === 'pos' && n === 3 ? `pos(${ks[0]}, ${ks[1]}).depth(${ks[2]})` : `${c}(${ks.join(', ')})`}`
  }
  const gap = (a, b) => {
    let row = [...Array(b.length + 1).keys()]
    for (let i = 1; i <= a.length; i++) row = row.reduce((r, v, j) => [...r, j ? Math.min(v + 1, r[j - 1] + 1, row[j - 1] + (a[i - 1] !== b[j - 1])) : i], [])
    return row[b.length]
  }
  const guess = (n, names) => {
    const [far, near] = names.map(m => [gap(n.toLowerCase(), m.toLowerCase()), m]).sort((x, y) => x[0] - y[0])[0]
    return far <= Math.min(2, near.length / 2) && near
  }
  const picks = (k, o, names) => {
    must(o && typeof o === 'object' && !Array.isArray(o), `${k} takes options written in braces: ${names.join(', ')}`)
    for (const n of Object.keys(o)) {
      if (names.includes(n)) continue
      const near = guess(n, names)
      must(false, `${k} has no option "${n}": ${near ? `did you mean ${near}?` : `it takes ${names.join(', ')}`}`)
    }
    return o
  }
  const eg = { video: 'clips/surf.mp4', sound: 'music/track.mp3', image: 'photos/valley.jpg', captions: 'subs.srt', look: 'looks/warm.cube', inputLut: 'looks/gamma.cube' }
  const filed = (k, p) => must(typeof p === 'string', `${k} is written ${k}("${eg[k]}"), with the path of a file in quotes`)
  const dotted = (k, p) => must(__dots(p), `${k} takes points of two numbers, like [[0, 0], [0.5, 0.6], [1, 1]]`)
  const vets = {
    look: (p, k = 100) => {
      filed('look', p)
      fin('look', k)
    },
    inputLut: p => filed('inputLut', p),
    curve: (n, p) => {
      must(typeof n === 'string', 'curve takes "luma", "red", "green" or "blue" first, like curve("luma", [[0, 0], [1, 1]])')
      dotted('curve', p)
    },
    wheel: (n, o) => {
      must(typeof n === 'string' && o, 'wheel takes "shadows", "midtones" or "highlights" first, like wheel("midtones", { hue: 40, amount: 0.4 })')
      opts('wheel', picks('wheel', o, ['hue', 'amount', 'luma']), ['hue', 'amount', 'luma'])
    },
    vignette: o => opts('vignette', picks('vignette', o, ['amount', 'midpoint', 'roundness', 'feather']), ['amount', 'midpoint', 'roundness', 'feather']),
    hslSecondary: o => {
      const { key, refine = {}, correction = {} } = picks('hslSecondary', o, ['key', 'refine', 'correction'])
      opts('hslSecondary', picks('hslSecondary key', key, ['color', 'range', 'soft']), ['range', 'soft'])
      picks('hslSecondary refine', refine, ['denoise', 'blur'])
      opts('hslSecondary', picks('hslSecondary correction', correction, ['exposure', 'temperature', 'tint', 'contrast', 'saturation', 'sharpen']), ['exposure', 'temperature', 'tint', 'contrast', 'saturation'])
    },
  }
  const hues = ['hueVsSat', 'hueVsHue', 'hueVsLuma', 'lumaVsSat', 'satVsSat'], tints = ['shadowTint', 'highlightTint'], dials = ['temperature', 'tint', 'saturation', 'exposure', 'contrast', 'highlights', 'shadows', 'whites', 'blacks', 'fadedFilm', 'vibrance', 'tintBalance']
  for (const k of hues) vets[k] = p => dotted(k, p)
  for (const k of tints) vets[k] = o => opts(k, picks(k, o, ['hue', 'amount']), ['hue', 'amount'])
  const paint = c => {
    must(typeof c !== 'function', 'a colour cannot be animated: write one hex colour, like "#ffffff", and fade between two clips to change it')
    must(typeof c === 'string' && hue.test(c), `${JSON.stringify(c)} is not a colour: write hex, like "#ffffff" or "#ffffff80", and click it for the colour wheel`)
    return c
  }
  const span = (k, t, some) => {
    const s = T(t)
    must(Math.abs(s) <= DAY && !(some && s <= 0), `${k} takes a time${some ? ' above 0' : ''}, in seconds or "m:ss", up to 24 hours`)
    return s
  }
  const cell = /^\d+:\d+$/, whole = n => typeof n === 'string' && (String(n >>> 0) === n || digits.test(n))
  const line = g => new Proxy(g(0, 0), { get: (t, n) => whole(n) ? g(+n, 0) : typeof n === 'string' && cell.test(n) ? g(...n.split(':').map(Number)) : t[n] })
  const spell = (of, p) => `${of.label ?? 'a group'}.${p === 'x' || p === 'y' ? 'pos.' : ''}${p}`
  const unread = (of, p) => {
    const name = spell(of, p)
    throw new Error(`${name} cannot be read inside a function: give it to a property as it is, or write add(${name}, 0.1) or mul(${name}, 2) for an offset or a multiple, or delay(${name}, 0.5) to follow it later`)
  }
  const asked = (of, p) => within && here() ? unread(of, p) : NaN
  const followed = (of, p) => Object.assign(() => unread(of, p), { of, k: p, [Symbol.toPrimitive]: () => asked(of, p) })
  const anim = (k, v) => typeof v === 'number' && v - v === 0 ? v : moving(k, v)
  const moving = (k, v) => {
    if (v?.apiece) throw new Error(lined(apiece(k, v.apiece), v.line))
    if (v?.of) {
      const { of, k: p } = v, name = spell(of, p)
      if (of.kids || !reads.includes(p) || k.startsWith('each')) throw new Error(lined(`${k} cannot follow ${name} (pos.x, pos.y, depth, scale, rotate, rotateX, rotateY and opacity of one clip can be followed, outside each)`))
      let f
      const led = () => f ??= read(of, p, of.mid)
      v = Object.assign((t, d, T) => led()(T), { [run]: (n, d, from, lag) => led().all(n, from, lag), [calm]: 'drawn', [late]: true })
    }
    if (typeof v !== 'function') throw new Error(lined(`${k} takes a number, keys${k.startsWith('each') ? ' or a function of time' : `, a function of time or another clip's value${v?.$ ? ', like title.depth' : ''}`}`))
    return Object.assign((t, d, T) => v(t, d, T), { line: at || here(), [run]: v[run], [calm]: v[calm], [late]: v[late], [same]: v[same] ?? v })
  }
  const num = (v, t, d, T) => typeof v === 'number' ? v : v(t, d, T)
  const ones = new WeakMap()
  const remap = (s, f) => Object.assign(s.map(f), { [jump]: s[jump] })
  const over = (g, f) => typeof g === 'number' ? f(g) : Object.assign((t, d, T) => f(g(t, d, T)), { line: g.line, [run]: g[run] && ((n, d, from) => remap(g[run](n, d, from), f)), [calm]: g[calm] })
  const tilt = d => d.kind === 'camera' && (d[stands] || d.parent?.[rides]) ? over(d.rotateX ?? 0, x => x + 90) : d.rotateX
  const times = (k, a, x) => {
    const b = anim(k, x)
    return typeof a === 'number' && typeof b === 'number' ? anim(k, a * b) : product(k, a, b)
  }
  const product = (k, a, b) => {
    const moves = [a, b].filter(v => typeof v === 'function'), calms = moves.map(v => v[calm])
    const all = moves.every(v => v[run]) && ((n, d, from) => {
      const [p, q] = moves.map(v => v[run](n, d, from)), still = typeof a === 'number' ? a : b
      return q ? Object.assign(p.map((x, i) => x * q[i]), { [jump]: [...p[jump] ?? [], ...q[jump] ?? []].sort((x, y) => x - y) }) : remap(p, x => x * still)
    })
    const one = a === 1 ? ones.get(b[same]) ?? ones.set(b[same], {}).get(b[same]) : undefined
    return anim(k, Object.assign((t, d, T) => num(a, t, d, T) * num(b, t, d, T), { [run]: all, [calm]: all && calms.every(Boolean) && (calms.includes('drawn') ? 'drawn' : true), [same]: one }))
  }
  const split = { __proto__: null, char: /\S/gu, word: /\S+/gu, line: /.+/gu }
  const fx = (d, f) => ({ ...d, fx: [...d.fx ?? [], f] })
  const bend = (s, t) => 0.5 * (2 * s[1] + (s[2] - s[0]) * t + (2 * s[0] - 5 * s[1] + 4 * s[2] - s[3]) * t * t + (3 * s[1] - s[0] - 3 * s[2] + s[3]) * t * t * t)
  const turns = ([a, b, c, e]) => {
    const x = 3 * (3 * b - a - 3 * c + e), y = 2 * (2 * a - 5 * b + 4 * c - e), z = c - a
    const q = -0.5 * (y + (y < 0 ? -1 : 1) * Math.sqrt(Math.max(y * y - 4 * x * z, 0)))
    return [q / x, z / q].filter(t => t > 0 && t < 1)
  }
  const picker = d => {
    const p = d.points.map(q => q.map(v => num(v, 0, D, 0))), n = p.length, open = d.size > 0 && !d.closed
    return { p, n, open, pick: j => p[open ? Math.min(Math.max(j, 0), n - 1) : (j % n + n) % n] }
  }
  const across = (d, i) => {
    const { p, n, open, pick } = picker(d), own = p.map(q => q[i])
    if (!d.curve) return own
    return own.concat(own.slice(0, open ? n - 1 : n).flatMap((_, k) => {
      const span = [-1, 0, 1, 2].map(o => pick(k + o)[i])
      return turns(span).map(t => bend(span, t))
    }))
  }
  const trace = (d, steps) => {
    const { p, n, open, pick } = picker(d), out = []
    if (!d.curve) return open ? p : [...p, p[0]]
    let near
    for (let i = 0; i <= (open ? n - 1 : n) * steps; i++) {
      if (i % steps === 0) near = [0, 1].map(x => [-1, 0, 1, 2].map(o => pick(i / steps + o)[x]))
      out.push(near.map(s => bend(s, i % steps / steps)))
    }
    return out
  }
  const roads = new Map()
  const ride = d => {
    if (roads.has(d)) return roads.get(d)
    const pts = trace(d, 48), far = [0]
    for (let i = 1; i < pts.length; i++) far.push(far[i - 1] + Math.hypot((pts[i][0] - pts[i - 1][0]) * W[0], (pts[i][1] - pts[i - 1][1]) * W[1]))
    return roads.set(d, share => {
      const s = (d.size > 0 && !d.closed ? Math.min(Math.max(share, 0), 1) : share - Math.floor(share)) * far.at(-1)
      let i = 1, j = far.length - 1
      while (i < j) {
        const m = (i + j) >> 1
        if (far[m] < s) i = m + 1
        else j = m
      }
      const t = (s - far[i - 1]) / (far[i] - far[i - 1] || 1)
      return [0, 1].map(x => pts[i - 1][x] + (pts[i][x] - pts[i - 1][x]) * t)
    }).get(d)
  }
  const lone = () => ({ src: '', video: false, audio: false, home: at, id: ++N })
  const lit = o => {
    must(o && typeof o === 'object' && ['parallel', 'spot', 'point'].includes(o.kind ?? 'parallel'), 'light is written light({ kind: "spot", color: "#ffffff", power: 1, cone: 45, inner: 30, shadow: true }), with kind "parallel", "spot" or "point"')
    picks('light', o, ['kind', 'color', 'power', 'cone', 'inner', 'shadow', 'darkness', 'diffusion'])
    must(!o.shadow || o.kind !== 'point', 'a point light casts no shadows: make it a spot')
    const cone = o.kind === 'spot' ? fin('cone', o.cone ?? 45, 1, 170) : 0
    return {
      kind: 'light', lamp: o.kind ?? 'parallel', color: paint(o.color ?? '#ffffff'), power: fin('power', o.power ?? 1, 0), size: cone,
      shadow: !!o.shadow, darkness: fin('darkness', o.darkness ?? 1, 0, 1), diffusion: fin('diffusion', o.diffusion ?? 0, 0), inner: fin('inner', o.inner ?? 0, 0, cone || 170, cone ? 'width of the cone' : undefined),
    }
  }
  const inside = (d, list, what, name) => {
    must(d.kind === 'model', `${what} with a name is taken from a model, like model("room.glb").${what}("Key")`)
    const told = JSON.parse(__model(d.src, 'model', at, S.fps, d.animation ?? ''))
    const found = name == null ? told[list][0] : told[list].find(x => x.name === name)
    must(found, `${stem(d.src)} has no ${what}${name == null ? '' : ` called ${name}`}: it has ${told[list].map(x => x.name).join(', ') || 'none'}`)
    return { ...found, bounds: told.bounds, fps: S.fps }
  }
  const nearest = T => Math.round(T * S.fps + 1e-6)
  const ridden = (d, { poses, bounds: [lo, hi], fps }) => {
    const long = Math.max(...hi.map((v, i) => v - lo[i])) || 1, unit = d.size || 0.5, deg = 180 / Math.PI
    const mid = ['x', 'y', 'depth'].map(k => { let f; return T => (f ??= read(d, k, true))(T) })
    const born = () => script(Q.get(d.id) ?? { start: 0 }).start
    const now = T => poses[Math.min(Math.max(Math.round(d.in * fps + (nearest(T) - nearest(born())) * d.speed), 0), poses.length - 1)]
    const off = (T, i) => (d.size ? now(T)[i * 4 + 3] : (now(T)[i * 4 + 3] - (lo[i] + hi[i]) / 2) / long) * unit
    const put = f => anim('model', (t, n, T) => f(T))
    return {
      parent: d, [owned]: true, mid: true, rotate: put(T => Math.atan2(-now(T)[1], now(T)[0]) * deg), rotateX: put(T => Math.atan2(now(T)[6], -now(T)[10]) * deg), rotateY: put(T => Math.asin(Math.min(1, Math.max(-1, now(T)[2]))) * deg),
      pos: [put(T => mid[0](born()) + off(T, 0)), put(T => mid[1](born()) - off(T, 1) * W[0] / W[1])], depth: put(T => mid[2](born()) - off(T, 2)),
    }
  }
  const owns = (d, op, [mine, theirs], how) => hint(`${d.label} comes from the model ${d.parent.label}, and ${op} takes the model's place, so the model no longer places it: ${mine} a ${d.kind} of your own, like ${d.kind}().${how}, or ${theirs} and take ${d.label} from it, like ${d.parent.label}.${how}.${d.kind}("${d.label}")`)
  const coord = v => v == null ? null : anim('pos', v)
  const ops = {
    __proto__: null,
    trim: (d, a, b) => {
      must(!d.kids, 'trim works on one clip, not a stack or cat: trim the clips inside')
      const top = d.total ? Math.ceil(d.total * 1e3) / 1e3 : DAY, early = span('trim', a), e = b == null ? d.out : span('trim', b), gap = Math.ceil(-early * 1e3 - 1e-6) / 1e3
      const back = !d.total ? 'start it at 0 or later' : gap <= d.total ? `for its last ${secs(gap)}, write trim(${+(d.total - gap).toFixed(3)})` : `${d.label} is only ${secs(d.total)} long`
      if (early <= -1e-6) hint(`trim starts ${secs(gap)} before ${d.label} begins, so it plays from the start: ${back}`)
      const s = Math.max(0, early)
      must(b == null || e > s, `trim(${early > -1e-6 ? s : early}, ${e}) ends at or before its start: write the start first, like trim(1, 4)`)
      must(s < top, `trim starts ${secs(s)} in, but ${d.label} is only ${secs(top)} long`)
      if (b != null && e > top + 0.05) hint(`trim ends ${secs(e)} in, but ${d.label} is only ${secs(top)} long: it plays to its end, so leave the end out`)
      if (e != null) must(e > s, `trim(${s}) starts at or after where ${d.label} ends, ${secs(e)} in`)
      return { ...d, in: s, out: e == null ? null : Math.min(e, top), cut: true }
    },
    for: (d, s) => d.loop > 1 ? { ...d, cap: [span('for', s, true), at] } : { ...d, dur: span('for', s, true), held: at },
    at: (d, t) => ({ ...d, at: span('at', t) }),
    shift: (d, s) => ({ ...d, shift: d.shift + span('shift', s) }),
    speed: (d, x) => {
      must(!d.kids, 'speed goes before merge, like stack(a, b).speed(2).merge(), and speeds up each clip inside')
      const s = d.speed * x, wide = 'speed takes a number from 0.001 to 1000'
      must(x > 0, wide)
      const pace = s >= 1e-3 && s <= 1e3 ? null : d.pace ?? lined(d.speed === 1 ? wide : `speed(${x}) on a clip already at speed ${d.speed} makes ${s}: speeds multiply, and take 0.001 to 1000 in all`)
      return { ...d, speed: s, pace }
    },
    reverse: d => {
      must(!d.kids, 'reverse plays one clip backwards, not a stack or cat: reverse the clips inside, and write the clips of a cat in the opposite order')
      must(d.kind !== 'model', 'reverse is for a video or a sound, not a model')
      return { ...d, back: !d.back }
    },
    volume: (d, x) => {
      must(x >= 0, 'volume takes a number from 0 to 1000: 0 is silent, 1 leaves it as it is')
      return { ...d, gain: d.gain * x }
    },
    mute: d => ({ ...d, gain: 0 }),
    fade: (d, a, b = a, m = 0.5, n = 0.5) => {
      must([a, b].every(x => Number.isFinite(x) && x >= 0), 'fade takes seconds, 0 or more')
      must([m, n].every(x => x >= 0.05 && x <= 0.95), 'fade takes its curves from 0.05 to 0.95: 0.5 is a straight line')
      return { ...d, [d.loop > 1 ? 'whole' : 'fade']: [a, b, [m, n, at]] }
    },
    scale: (d, x, y, z) => {
      must(typeof y !== 'number' || z !== undefined, 'scale takes one number, a function of time or keys, which sizes the clip across and down alike')
      return { ...d, scale: times('scale', d.scale, x) }
    },
    pos: (d, x, y) => ({ ...d, pos: Object.assign(x?.k === 'pos' && y === undefined ? [coord(x.x), coord(x.y)] : [coord(x), coord(y)], { line: at }) }),
    centered: d => ({ ...d, mid: true }),
    opacity: (d, x) => ({ ...d, opacity: times('opacity', d.opacity, fit('opacity', x, 0, 1)) }),
    rotate: (d, x) => ({ ...d, rotate: anim('rotate', x) }),
    shown: (d, x) => ({ ...d, shown: anim('shown', x) }),
    depth: (d, z) => ({ ...d, depth: anim('depth', z) }),
    rotateX: (d, x) => ({ ...d, depth: d.depth ?? 0, rotateX: anim('rotateX', x) }),
    rotateY: (d, x) => ({ ...d, depth: d.depth ?? 0, rotateY: anim('rotateY', x) }),
    aim: (d, x, y, z) => {
      must(d.kind === 'camera' || d.kind === 'light', 'aim goes on a camera or a light, like camera().aim(0.5, 0.5, 0)')
      return { ...d, aim: [x ?? 0.5, y ?? 0.5, z ?? 0].map(v => anim('aim', v)) }
    },
    follow: (d, path, far) => {
      const p = path?.$
      must(p?.kind === 'path' && p.points.every(q => q.every(v => typeof v === 'number')), 'follow takes a path whose points stay still and how far along it, like camera().follow(trail, keys([0, 0], [4, 1]))')
      if (d[owned]) owns(d, 'follow', ['follow with', 'make the model follow the path'], 'follow(road, 0.5)')
      else if (d.parent && !d.parent[rides]) hint(`${d.label} already has a parent, and follow takes its place, so the parent no longer moves it: parent the path instead, like road.parent(rig)`)
      const share = anim('follow', far), cam = d.kind === 'camera'
      const at = (T, by) => ride(p)(num(share, T, D, T) + by)
      const turn = (t, n, T) => {
        const [a, b] = [at(T, -0.005), at(T, 0.005)]
        return Math.atan2((b[0] - a[0]) * W[0], (a[1] - b[1]) * W[1]) * 180 / Math.PI
      }
      const spot = [0, 1].map(i => anim('follow', (t, n, T) => at(T, 0)[i])), home = [0, 1].map(i => anim('follow', () => at(0, 0)[i]))
      const carrier = clip(ops.parent({ ...empty().$, pos: spot, depth: p.depth ?? 0, rotate: cam ? anim('follow', turn) : 0, [rides]: true }, path)).$
      return { ...d, pos: home, mid: true, depth: p.depth ?? 0, rotateX: d[owned] && cam ? 0 : d.rotateX, parent: carrier, [owned]: false }
    },
    parent: (d, p) => {
      must(p?.$ && !p.$.kids, 'parent takes an empty or one clip, like title.parent(rig)')
      if (d[owned]) owns(d, 'parent', ['parent', 'parent the model'], 'parent(rig)')
      else if (d.parent?.[rides]) hint(`${d.label} already follows a path, and parent takes its place, so it stays where it first was on the path: parent the path instead, like road.parent(rig)`)
      return { ...d, depth: d.depth ?? 0, parent: p.$, [stands]: d[stands] || d.parent?.[rides], [owned]: false }
    },
    casts: (d, x = true) => {
      must([true, false, 'only'].includes(x), 'casts takes true, false or "only", like title.casts("only")')
      return { ...d, depth: d.depth ?? 0, casts: x === 'only' ? x : x ? 'on' : '' }
    },
    accepts: (d, x = true) => {
      must([true, false, 'only'].includes(x), 'accepts takes true, false or "only", like floor.accepts("only")')
      return { ...d, accepts: x === 'only' ? x : x ? '' : 'off' }
    },
    camera: (d, name) => {
      const c = inside(d, 'cameras', 'camera', name)
      return { ...lone(), ...ridden(d, c), kind: 'camera', label: c.name, fov: c.yfov, aperture: 0 }
    },
    light: (d, name, o = {}) => {
      const l = inside(d, 'lights', 'light', name)
      const hex = l.color.map(v => Math.round(255 * Math.min(1, v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055)).toString(16).padStart(2, '0')).join('')
      return { ...lone(), ...ridden(d, l), ...lit({ kind: l.kind, color: `#${hex}`, power: l.power, cone: l.cone, inner: l.inner, ...o }), label: l.name }
    },
    each: (d, by, f) => {
      if (!split[by] || typeof f !== 'function') throw new Error(lined(`each is written each("char", i => ({ opacity: 1 })) with "char", "word" or "line"`))
      const m = [...d.src.matchAll(split[by])], n = s => [...s].length
      let to = 0, past = 0
      return {
        ...d,
        parts: [...d.parts ?? [], ...m.map((w, i) => {
          const o = picks('each', f(i, m.length), ['opacity', 'x', 'y', 'scale', 'rotate']), from = to + n(d.src.slice(past, w.index)), v = (k, z) => anim(`each ${k}`, o[k] ?? z)
          ;[to, past] = [from + n(w[0]), w.index + w[0].length]
          return { from, to, opacity: anim('each opacity', fit('each opacity', o.opacity ?? 1, 0, 1)), x: v('x', 0), y: v('y', 0), scale: v('scale', 1), rotate: v('rotate', 0) }
        })],
      }
    },
    blend: (d, m) => {
      must(m === 'multiply' || m === 'normal', 'blend is "multiply" or "normal"')
      return { ...d, blend: m === 'normal' ? '' : m }
    },
    fps: (d, n) => {
      must(n > 0 && n <= 240, 'fps takes a number above 0, up to 240')
      return { ...d, step: n }
    },
    matte: (d, m, how = 'alpha', more) => {
      const modes = ['alpha', 'alphaInverted', 'luma', 'lumaInverted'], near = typeof how === 'string' && guess(how, modes)
      must(m?.$, 'matte takes a clip, like title.matte(shape)')
      must(modes.includes(how), `matte is "alpha", "alphaInverted", "luma" or "lumaInverted"${near ? `: did you mean "${near}"?` : ''}`)
      must(more === undefined, 'matte takes a clip and a mode, like title.matte(shape, "alphaInverted")')
      must(!d.matte, `${d.label} already has a matte, and a clip takes one: stack two mattes to show through either, like .matte(stack(a, b)), or give the matte its own to show through both, like .matte(a.matte(b))`)
      return { ...d, matte: [m.$, how] }
    },
    lens: (d, fov) => fx(d, { lens: held('lens', anim('lens', fov), -170, 170) }),
    blur: (d, r) => fx(d, { blur: held('blur', anim('blur', r), -Infinity, 16384, 'widest a picture can be') }),
    levels: (d, black, white, channel = 'rgb') => {
      must(['rgb', 'alpha'].includes(channel), 'levels is written levels(0.2, 0.8) or levels(0.2, 0.8, "alpha")')
      const b = fin('levels black', black, 0, 0.99)
      return fx(d, { levels: [b, fin('levels white', white, Math.round(b * 100 + 1) / 100, 1), channel === 'alpha'] })
    },
    noise: (d, amount, seed = 0) => fx(d, { noise: [fin('noise', amount, 0, 1), anim('noise', seed)] }),
    fractal: (d, o = {}) => {
      picks('fractal', o, ['scale', 'seed'])
      return fx(d, { fractal: { scale: fin('fractal scale', o.scale ?? 100, 1), seed: anim('fractal seed', o.seed ?? 0) } })
    },
    roughen: (d, o = {}) => {
      picks('roughen', o, ['border', 'scale', 'sharpness', 'seed'])
      return fx(d, {
        roughen: {
          border: fin('roughen border', o.border ?? 8, 0), scale: fin('roughen scale', o.scale ?? 100, 1), sharp: fin('roughen sharpness', o.sharpness ?? 1, 0),
          seed: anim('roughen seed', o.seed ?? 0),
        },
      })
    },
    displace: (d, o = {}) => {
      picks('displace', o, ['amount', 'size', 'seed'])
      return fx(d, {
        displace: { amount: anim('displace amount', o.amount ?? 50), size: fin('displace size', o.size ?? 100, 1), seed: anim('displace seed', o.seed ?? 0) },
      })
    },
    merge: d => {
      must(d.kids, 'merge is for a stack or cat')
      return { ...d, kind: 'group', src: '', video: true, audio: false, label: 'group' }
    },
    loop: (d, n) => {
      must(Number.isInteger(n) && n > 0 && n <= 1000, 'loop takes a whole number from 1 to 1000')
      return d.cap || d.whole ? { at: d.at, shift: d.shift, cat: false, kids: [clip({ ...d, at: undefined, shift: 0 })], nest: (d.nest ?? 0) + 1, loop: n } : { ...d, loop: n }
    },
  }
  const reach = { saturation: [0, 200], exposure: [-5, 5], fadedFilm: [0, 100] }
  const dial = (k, x) => fit(k, x, ...reach[k] ?? [-100, 100])
  const grade = (d, g) => ({ ...d, grade: { ...d.grade, ...g } })
  const sorted = p => [...p].sort((a, b) => a[0] - b[0])
  const part = (k, names, d, n, v) => {
    if (!names.includes(n)) throw new Error(lined(`${k}("${n}") must be one of ${names.join(', ')}`))
    return grade(d, { [k]: { ...d.grade?.[k], [n]: v } })
  }
  const tone = {
    sharpen: d => ({ ...d }),
    look: (d, p, k = 100) => grade(d, { look: [__lut(p, 'look', at), fit('look', k, 0, 200)] }),
    inputLut: (d, p) => grade(d, { inputLut: __lut(p, 'inputLut', at) }),
    curve: (d, n, p) => part('curve', ['luma', 'red', 'green', 'blue'], d, n, sorted(p)),
    wheel: (d, n, o) => part('wheel', ['shadows', 'midtones', 'highlights'], d, n, [o.hue ?? 0, fit('wheel amount', o.amount ?? 0, 0, 1), fit('wheel luma', o.luma ?? 0, -1, 1)]),
    hslSecondary: (d, { key, correction: c = {} }) => grade(d, {
      hslSecondary: {
        color: paint(key.color), range: fit('hslSecondary range', key.range ?? 20, 0, 100), soft: fit('hslSecondary soft', key.soft ?? 10, 0, 100),
        ...Object.fromEntries(['exposure', 'temperature', 'tint', 'contrast', 'saturation'].map(k => [k, dial(k, c[k] ?? (k === 'saturation' ? 100 : 0))])),
      },
    }),
    duotone: (d, a, b) => grade(d, { duotone: [paint(a), paint(b)] }),
    vignette: (d, o) => grade(d, {
      vignette: {
        amount: fit('vignette amount', o.amount ?? 0, -3, 3), midpoint: fit('vignette midpoint', o.midpoint ?? 50, 0, 100),
        roundness: fit('vignette roundness', o.roundness ?? 0, -100, 100), feather: fit('vignette feather', o.feather ?? 50, 0, 100),
      },
    }),
  }
  for (const k of dials) tone[k] = (d, x) => grade(d, { [k]: dial(k, x) })
  for (const k of hues) tone[k] = (d, p) => grade(d, { [k]: sorted(p) })
  for (const k of tints) tone[k] = (d, o) => grade(d, { [k]: [o.hue ?? 0, fit(`${k} amount`, o.amount ?? 0, 0, 1)] })
  Object.assign(ops, tone)
  const deep = ['speed', 'volume', 'mute', 'fade', 'scale', 'pos', 'centered', 'opacity', 'rotate', 'depth', 'rotateX', 'rotateY', 'parent', 'casts', 'accepts', 'shown', 'each', 'blend', 'fps', 'matte', 'lens', 'blur', 'levels', 'noise', 'fractal', 'roughen', 'displace', ...Object.keys(tone)]
  const loud = ['volume', 'mute'], heard = ['trim', 'for', 'at', 'shift', 'speed', 'reverse', 'volume', 'mute', 'fade', 'loop']
  const nums = new Set(['speed', 'volume', 'loop', 'fps', 'sharpen', ...dials])
  const called = Object.keys(ops).join(' ')
  const takes = { __proto__: null, mute: 0, centered: 0, merge: 0, reverse: 0, trim: 2, fade: 4, pos: 2, follow: 2, light: 2, each: 2, matte: 2, noise: 2, look: 2, curve: 2, wheel: 2, duotone: 2, aim: 3, levels: 3 }
  const moved = { __proto__: null, rotateZ: 'rotate', rotation: 'rotate', orientation: 'rotateX and rotateY', position: 'pos', pointAt: 'aim', lookAt: 'aim', orbit: 'aim, with the camera parented to a turning empty()', shadow: 'casts', mask: 'matte' }
  const gone = { __proto__: null, substr: 'slice' }, peek = eval
  const methods = v => {
    const all = new Set()
    for (let o = Object(v); o; o = Object.getPrototypeOf(o)) for (const k of Object.getOwnPropertyNames(o)) if (typeof Object.getOwnPropertyDescriptor(o, k).value === 'function') all.add(k)
    return [...all]
  }
  const spread = (kids, k, a) => kids.map(c => c.$.mix == null ? work(c.$, k, 0, a) : k === 'speed' ? clip({ ...c.$, mix: c.$.mix / a[0] }) : c)
  const work = (d, k, n, a) => {
    must(d.mix == null, `${k} does not go on a dissolve: it sits between two clips of a cat as it is, like cat(a, dissolve(), b)`)
    if (nums.has(k) && !Number.isFinite(a[0])) throw new Error(lined(`${k} takes a number`))
    if (n && vets[k]) vets[k](a[0], a[1])
    if (!d.kids && d.kind !== 'text' && (k === 'each' || k === 'shown' && !(d.kind === 'path' && d.size))) throw new Error(lined(k === 'shown' ? 'shown is for text, caption and a path with a width' : 'each is for text and caption'))
    if (n && (d.kind === 'sound' || d.kind === 'video' && !d.video) && !heard.includes(k)) throw new Error(lined(`${d.label} is a sound, with no picture for ${k}: a sound takes ${heard.join(', ')}`))
    if (n && (d.kind === 'light' || d.kind === 'camera') && (k === 'casts' || k === 'accepts')) hint(`${k} goes on a clip or a model and does nothing on a ${d.kind}: shadows come from light({ shadow: true })`)
    const o = d.kids && (d.kind ? loud : deep).includes(k) && !(k === 'fade' && d.loop > 1) ? { ...d, kids: spread(d.kids, k, a) } : ops[k](d, a[0], a[1], a[2], a[3])
    const most = takes[k] ?? 1
    if (n && a.length > most) hint(`${k} takes ${['no value', 'one value', 'two values', 'three values', 'four values'][most]}, not ${a.length}: the rest does nothing`, n)
    o.line = n || d.line
    return clip(o)
  }
  const call = (d, k, n, a) => {
    if (within && reads.includes(k)) unread(d, k)
    at = n
    return work(d, k, n, a)
  }
  const method = d => (n, k, ...a) => call(d, k, n, a)
  const act = (d, k, n) => {
    const f = (...a) => call(d, k, n, a)
    f.of = d
    f.k = k
    if (reads.includes(k)) f[Symbol.toPrimitive] = () => asked(d, k)
    return k === 'pos' ? Object.assign(f, { x: followed(d, 'x'), y: followed(d, 'y') }) : f
  }
  const bound = (d, k) => line(n => act(d, k, n))
  const opaque = () => { throw new Error('a clip cannot be used as text or a number') }
  const chained = {
    get: (d, k) => k === '$' ? d : k === '__m' ? method(d) : k in ops ? bound(d, k) : k === Symbol.toPrimitive ? opaque : k in d ? d[k] : undefined,
    ownKeys: d => [...new Set([...Reflect.ownKeys(base), ...Reflect.ownKeys(d)])],
    getOwnPropertyDescriptor: (d, k) => k in d ? { value: d[k], writable: true, enumerable: true, configurable: true } : undefined,
    getPrototypeOf: () => Object.prototype,
  }
  const clip = d => new Proxy(Object.setPrototypeOf(d, base), chained)
  Object.defineProperty(Object.prototype, '__m', { value(n, k, ...a) {
    if (typeof this[k] !== 'function') throw new Error(lined(`${k} is a clip method, and this is not a clip`, n))
    return this[k](...a)
  } })
  const base = { __proto__: null, in: 0, out: null, speed: 1, gain: 1, fade: [0, 0], scale: 1, opacity: 1, rotate: 0, shown: 1, shift: 0, loop: 1 }
  const leaf = f => line((n, col) => (...a) => { at = n; const d = f.apply(null, a); return clip({ ...d, line: n, home: n, col, label: L[n] ?? d.label, id: ++N }) })
  const stem = p => p.split('/').pop().replace(/\.\w+$/, '')
  const swaps = { __proto__: null, position: 'pos', rotation: 'rotate', duration: 'for', muted: 'mute', width: 'scale', height: 'scale' }
  const none = (k, o, only) => {
    if (!o || typeof o !== 'object' || Array.isArray(o) || o.$) return
    const [n] = Object.keys(o), m = swaps[n] ?? n
    const some = k === 'sound' ? heard : Object.keys(ops).filter(m => !['each', 'shown', 'merge'].includes(m) && (k === 'video' || !loud.includes(m)))
    if (n !== undefined) hint(`${k} has no option "${n}": ${some.includes(m) ? `write .${m}() after it` : `it takes only ${only}`}`)
  }
  const file = (kind, pick) => leaf((p, o) => {
    filed(kind, p)
    none(kind, o, 'the path of a file')
    const m = JSON.parse(__probe(p, kind, at))
    must(kind === 'sound' ? m.audio : kind === 'image' ? m.video && m.dur <= 0.04 : m.video || m.audio, `${kind}("${p}") cannot be read as ${kind === 'image' ? 'a still image' : kind}`)
    return { kind, src: m.path, w: m.w, h: m.h, native: m.native, label: stem(p), ...pick(m) }
  })
  const typeface = name => {
    const key = String(name)
    if (!F.has(key)) F.set(key, __font(key, 'font', at).split('\0'))
    return F.get(key)
  }
  const low = [null, 0.84]
  const words = (k, size, pos, wide) => leaf((s, o = {}) => {
    must(s != null && (s.$ || !['object', 'function'].includes(typeof s)), `${k} is written ${k}("hello", { size: 72, color: "#ffffff" })`)
    if (typeof o !== 'object') throw new Error(lined(`options are written { size: 72, color: "#ffffff" }`))
    picks(k, o, ['size', 'color', 'font', 'background', 'outline', 'outlineWidth', 'align', 'width'])
    const wrap = o.width === undefined ? wide : o.width
    must(wrap == null || typeof wrap === 'number' && wrap > 0 && wrap <= 4, 'width is a share of the frame\'s width, like 0.8')
    if (!['left', 'center', 'right'].includes(o.align ?? 'center')) throw new Error(lined(`align is "left", "center" or "right"`))
    must(o.size == null || Number.isFinite(o.size) && o.size >= 0, 'size takes a number, 0 or more')
    must(o.outlineWidth == null || Number.isFinite(o.outlineWidth) && o.outlineWidth >= 0, 'outlineWidth takes a number, 0 or more')
    const font = o.font == null ? undefined : typeface(o.font)
    const out = {
      kind: 'text', src: String(s), video: true, audio: false, size: o.size ?? size, color: paint(o.color ?? '#ffffff'), font: font ? font[0] : '', pos, label: String(s),
      background: o.background == null ? o.background : paint(o.background), outline: o.outline == null ? '' : paint(o.outline), outlineWidth: o.outlineWidth, align: o.align, wrap,
    }
    if (font?.[1]) out.face = +font[1]
    return out
  })
  const shape = (kind, n, how, names, make) => leaf((...a) => {
    const o = a[n] ?? {}
    if (!(a.length >= n && a.slice(0, n).every(Number.isFinite)) || typeof o !== 'object') throw new Error(lined(`${kind} is written ${how}`))
    picks(kind, o, names)
    return { kind, src: '', video: true, audio: false, color: paint(o.color ?? '#ffffff'), label: kind, ...make(a, o) }
  })
  const group = (cat, k) => line(n => (...kids) => {
    at = n
    let nest = 1, open, first, shown
    kids.flat().forEach((c, i) => {
      const d = c?.$
      must(d, `${k} takes clips, but item ${i + 1} is not a clip`)
      if (d.nest >= nest) nest = d.nest + 1
      if (d.mix == null) return [shown, open] = [shown || vid(d), open && !vid(d)]
      if (!cat || open) throw new Error(lined(cat ? 'two dissolves in a row: a dissolve goes between two clips, like cat(a, dissolve(), b)' : between, d.line))
      open = true
      first ??= d.line
    })
    if (first && !shown) throw new Error(lined('dissolve mixes one picture into the next, and this cat has no clip with a picture: sounds in a cat all start together, so fade each one instead, like .fade(1)', first))
    if (nest > nested[0]) nested = [nest, nested[1] || (nest > 100 ? n : 0)]
    return clip({ cat, kids: kids.flat(), nest })
  })
  const between = 'dissolve goes between two clips of a cat, like cat(a, dissolve(), b)'
  const pile = group(false, 'stack')
  const out3 = x => 1 - (1 - x) ** 3, tame = f => Object.assign(f, { [calm]: true })
  const eases = {
    __proto__: null,
    linear: x => x,
    step: () => 0,
    slowIn: x => x ** 3,
    slowOut: out3,
    slowInSlowOut: x => x < 0.5 ? 4 * x ** 3 : out3(2 * x - 1) / 2 + 0.5,
    smooth: x => x * x * (3 - 2 * x),
    springOut: x => 1 - Math.exp(-6 * x) * Math.cos(4.5 * Math.PI * x),
    overshootOut: x => 1 + 2.70158 * (x - 1) ** 3 + 1.70158 * (x - 1) ** 2,
    bounceOut: x => {
      const [c, b] = x < 1 / 2.75 ? [0, 0] : x < 2 / 2.75 ? [1.5, 0.75] : x < 2.5 / 2.75 ? [2.25, 0.9375] : [2.625, 0.984375]
      return 7.5625 * (x - c / 2.75) ** 2 + b
    },
  }
  Object.values(eases).forEach(tame)
  const wire = (k, f) => line(n => (v, x) => {
    at = n
    if (!Number.isFinite(x)) throw new Error(lined(`${k} is written ${k}(title.pos.y, 0.5)`))
    return over(anim(k, v), y => f(y, x))
  })
  Object.assign(globalThis, {
    add: wire('add', (a, b) => a + b),
    mul: wire('mul', (a, b) => a * b),
    keys: line(n => (...k) => {
      at = n
      if (k.some(p => Array.isArray(p?.[1]))) return Object.assign(() => { throw new Error(lined(apiece('', k), n)) }, { apiece: k, line: n })
      const e = []
      let odd, D, T, up
      for (let i = __plain(k) ? k.length : 0; i < k.length; i++) {
        const p = k[i]
        if (!Array.isArray(p) || !Number.isFinite(p[0]) && !share.test(p[0]) || !Number.isFinite(p[1])) throw new Error(lined(`${written}`))
        const f = p[2] === undefined ? 'linear' : p[2]
        if (typeof f !== 'function' && !eases[f]) odd ??= [f]
        e.push(eases[f] ?? f)
      }
      must(k.length, written)
      if (odd) throw new Error(lined(`"${odd[0]}" is not an ease: use ${Object.keys(eases).join(', ')} or bezier`))
      const calmed = e.every(f => f[calm]), curves = e.some(f => f[curved]) ? e.map(f => f[curved]) : undefined
      const lay = d => {
        if (d === D && T) return
        const laid = k.map(p => typeof p[0] === 'string' ? parseFloat(p[0]) / 100 * d : p[0] < 0 ? d + p[0] : p[0])
        if (d == null && laid.some(Number.isNaN)) throw new Error(`keys with a time like -0.5 or "30%" need the clip's length to be read: give it, like (t, d) => k(t, d)`)
        ;[D, T, up] = [d, laid, laid.every((t, i) => !i || laid[i - 1] <= t)]
      }
      const next = t => {
        if (!up) return T.findIndex(s => t < s)
        let i = 0, j = T.length
        while (i < j) {
          const m = (i + j) >> 1
          if (t < T[m]) j = m
          else i = m + 1
        }
        return i < T.length ? i : -1
      }
      const lean = i => i > 0 && e[i] === eases.smooth && e[i + 1] === eases.smooth ? (k[i + 1][1] - k[i - 1][1]) / (T[i + 1] - T[i - 1]) : 0
      const mix = (t, i) => {
        if (i < 1) return k.at(i)[1]
        const h = T[i] - T[i - 1], s = (t - T[i - 1]) / h
        const glide = e[i] === eases.smooth ? h * (lean(i - 1) * (s ** 3 - 2 * s * s + s) + lean(i) * (s ** 3 - s * s)) : 0
        return k[i - 1][1] + (k[i][1] - k[i - 1][1]) * (e[i] ?? eases.linear)(s) + glide
      }
      const one = (t, d) => {
        lay(d)
        return mix(t, next(t))
      }
      const slow = (n, d, lag) => {
        lay(d)
        const s = []
        for (let f = 0, i = 0; f < n; f++) {
          let t = f / S.fps
          for (let j = 0; j < lag.length; j++) t -= lag[j]
          while (i < T.length && !(t < T[i])) i++
          s.push(mix(t, i < T.length ? i : -1))
        }
        return s
      }
      const all = (n, d, from, lag = []) => {
        const s = calmed && __ramp(k, d, n, S.fps, lag, curves) || slow(n, d, lag), by = lag.reduce((a, b) => a + b, 0)
        lay(d)
        const sudden = (t, i) => i && (e[i] === eases.step || t === T[i - 1]) && k[i][1] !== k[i - 1][1]
        const when = f => lag.reduce((x, l) => x - l, f / S.fps)
        const mark = t => {
          let f = Math.ceil((t + by) * S.fps)
          while (when(f - 1) >= t) f--
          while (when(f) < t) f++
          return Math.min(f, Math.max((t + by) * S.fps, f - 1 + 1e-6))
        }
        const first = Math.min(...T) + by, last = Math.max(...T) + by
        s[jump] = [...first > -1e-9 ? [-aside] : [], ...up ? T.flatMap((t, i) => sudden(t, i) ? [mark(t)] : []).filter(x => x >= 0 && x <= n - 1) : [], ...last < (n - 1) / S.fps + 1e-9 ? [n - 1 + aside] : []]
        return s
      }
      return Object.assign(one, { [run]: all, [calm]: calmed, [late]: true })
    }),
    bezier: line(n => (x1, y1, x2, y2) => {
      at = n
      must([x1, y1, x2, y2].every(Number.isFinite), 'bezier is written bezier(0.3, 0, 0.6, 1)')
      return Object.assign(tame(x => __bezier(x1, y1, x2, y2, x)), { [curved]: [x1, y1, x2, y2] })
    }),
    delay: line(n => (v, s) => {
      at = n
      if (v?.of) v = anim('delay', v)
      must(typeof v === 'function', 'delay is written delay(t => t * 90, 0.3), a function of time and the seconds it waits')
      fin('delay', s)
      if (v[late]) return Object.assign((t, d, T) => v(t - s, d, T - s), { [run]: (n, d, from, lag = []) => v[run](n, d, from, [...lag, s]), [late]: true })
      const [f, w] = v[wait] ? [v[wait][0], v[wait][1] + s] : [v, s]
      return Object.assign((t, d, T) => f(Math.max(t - w, 0), d, T - Math.min(t, w)), { [wait]: [f, w] })
    }),
    settings: line(n => (o = {}) => {
      at = n
      picks('settings', o, Object.keys(S))
      must(o.fps === undefined || Number.isInteger(o.fps) && o.fps > 0 && o.fps <= 240, 'fps takes a whole number from 1 to 240')
      must(o.size == null || Array.isArray(o.size) && o.size.length === 2 && o.size.every(v => v >= 1 && v <= 16384), 'size is written [1920, 1080], two numbers from 1 to 16384')
      if (o.size?.some(v => v % 2)) note ??= lined(`size [${o.size.join(', ')}] is rounded to [${o.size.map(even).join(', ')}], video files need even numbers`)
      must([undefined, 'auto', 'full', 'half', 'quarter'].includes(o.preview), 'preview is "auto", "full", "half" or "quarter"')
      must([undefined, true, false].includes(o.proxy), 'proxy is true or false')
      must(o.shutter === undefined || typeof o.shutter === 'number' && o.shutter >= 0 && o.shutter <= 720, 'shutter takes degrees from 0 to 720, like 180')
      for (const k in S) if (o[k] !== undefined) S[k] = o[k]
    }),
    video: file('video', m => ({ video: m.video, audio: m.audio, out: m.dur, total: m.dur })),
    sound: file('sound', m => ({ video: false, audio: m.audio, out: m.dur, total: m.dur })),
    image: file('image', () => ({ video: true, audio: false })),
    text: words('text', 72),
    caption: words('caption', undefined, low, 0.9),
    captions: line((n, col) => (p, o) => {
      at = n
      filed('captions', p)
      const cues = JSON.parse(__read(p, 'captions', n)), t = x => T(x.replace(',', '.'))
      if (!cues.length) hint(`captions("${p}") has no captions: each one needs a line with its times, like 00:00:01,000 --> 00:00:04,000`)
      return pile(cues.map(([row, a, z, s]) => {
        at = n
        if (!z) return hint(`captions("${p}") line ${row}: ${a} is not a time range like 00:00:01,000 --> 00:00:04,000, so this caption is left out`)
        const where = `captions("${p}") line ${row}: ${a} --> ${z}`, long = t(z) - t(a)
        if (long === 0) return hint(`${where} ends when it starts, so this caption is left out`)
        must(long > 0, `${where} is not a time range like 00:00:01,000 --> 00:00:04,000`)
        const c = caption[`${n}:${col}`](s.replace(/<\/?(?:i|b|u|font)(?:\s[^>]*)?>|\{\\[^}]*\}/gi, '').trim(), o)
        c.$.cue = true
        return c.at[n](t(a)).for[n](long)
      }).filter(Boolean))
    }),
    color: leaf((c, o) => {
      must(['string', 'function'].includes(typeof c), 'color is written color("#203040")')
      none('color', o, 'a hex colour')
      return { kind: 'color', src: paint(c), video: true, audio: false, label: c }
    }),
    rect: shape('rect', 2, 'rect(400, 120, { color: "#0008", radius: 12 })', ['color', 'radius'], ([w, h], o) => ({ w: Math.max(1, Math.round(w)), h: Math.max(1, Math.round(h)), radius: fin('radius', o.radius ?? 0) })),
    line: shape('line', 4, 'line(0.1, 0.5, 0.9, 0.5, { color: "#ffffff", width: 4 })', ['color', 'width'], (a, o) => ({ ends: a.slice(0, 4), size: fin('width', o.width ?? 4) })),
    path: leaf((p, o = {}) => {
      picks('path', o, ['color', 'curve', 'width', 'closed', 'dash', 'dashOffset'])
      must(typeof p !== 'function', 'path takes a list of points, and each number in a point takes keys or a function of time, like path([[keys([0, 0.2], [1, 0.4]), 0.2], [0.8, 0.3], [0.5, 0.8]])')
      must(Array.isArray(p) && typeof o === 'object' && p.length > (o.width ? 1 : 2) && p.every(q => Array.isArray(q) && q.length === 2), 'path is written path([[0.2, 0.2], [0.8, 0.3], [0.5, 0.8]], { color: "#ffffff", curve: true }), or with a width to draw the line through its points')
      must(p.length <= 1e4, `path has ${p.length} points, over 10000: use fewer points`)
      must(o.dash == null || o.width, 'dash needs a width: a path without one is filled, with no line to break into dashes, so write { width: 4, dash: [12, 8] }')
      must(o.dash == null || Array.isArray(o.dash) && o.dash.length === 2 && o.dash.every(v => v > 0), 'dash is written { width: 4, dash: [12, 8] }, a dash and a gap above 0')
      must(o.dashOffset == null || o.dashOffset === 0 || o.dash != null, 'dashOffset needs a dash: it slides the dashes along the line, so write { width: 4, dash: [12, 8], dashOffset: 3 }')
      return {
        kind: 'path', src: '', video: true, audio: false, color: paint(o.color ?? '#ffffff'), label: 'path', points: p.map(q => q.map(v => anim('path', v))), curve: !!o.curve,
        size: fin('width', o.width ?? 0, 0), closed: !!o.closed, dash: o.dash && [...o.dash.map(v => fin('dash', v, 0.5)), anim('dashOffset', o.dashOffset ?? 0)],
      }
    }),
    star: shape('star', 3, 'star(5, 80, 35, { color: "#ffffff" })', ['color'], ([n, outer, inner]) => {
      must(Number.isInteger(n) && n > 1 && n <= 100 && outer >= 1 && inner >= 0, 'star takes its points, from 2 to 100, then its outer and inner radius, like star(5, 80, 35)')
      return { w: Math.round(outer * 2), h: Math.round(outer * 2), size: n, radius: inner }
    }),
    camera: leaf((o = {}) => {
      must(typeof o === 'object', 'camera is written camera({ lens: 35, aperture: 300, focus: 1.2 })')
      picks('camera', o, ['lens', 'aperture', 'focus'])
      const lens = fin('lens', o.lens ?? 50, 1, 1000), aperture = fin('aperture', o.aperture ?? 0, 0)
      if (aperture > 16384) hint(`aperture ${aperture} is over 16384, wider than any picture: everything out of focus blurs away`)
      return { kind: 'camera', src: '', video: false, audio: false, label: 'camera', size: lens, depth: -lens / 36, aperture, focus: o.focus == null ? null : held('focus', anim('focus', o.focus), Math.round(lens / 36 / 64 * 1e4) / 1e4) }
    }),
    model: leaf((p, o = {}) => {
      must(!/\.blend$/i.test(p), 'model() reads .glb, .gltf, .fbx and .obj files: export this one from Blender as glTF')
      must(typeof p === 'string' && /\.(glb|gltf|fbx|obj)$/i.test(p) && typeof o === 'object', 'model is written model("case.glb", { light: "studio.exr", unit: 1 }), the file named with its extension: .glb, .gltf, .fbx or .obj')
      picks('model', o, ['light', 'unit', 'animation'])
      must(o.animation === undefined || typeof o.animation === 'string' && o.animation, 'animation takes the name of one of the model\'s animations, like "Run"')
      must(o.unit === undefined || o.unit > 0 && o.unit <= 1e6, 'unit takes a number above 0, the frame widths one metre spans')
      return { kind: 'model', src: __file(p, 'model', at), video: true, audio: false, label: stem(p), depth: 0, size: o.unit ?? 0, animation: o.animation, light: o.light == null ? '' : __file(o.light, 'light', at) }
    }),
    light: leaf((o = {}) => ({ src: '', video: false, audio: false, ...lit(o), label: 'light', depth: -1 })),
    empty: leaf(() => ({ kind: 'empty', src: '', video: false, audio: false, gain: 0, label: 'empty' })),
    cat: group(true, 'cat'),
    dissolve: line(n => (s = 1) => {
      at = n
      must(Number.isFinite(s) && s > 0 && s <= DAY, 'dissolve takes its length in seconds, above 0, like dissolve(0.5)')
      return clip({ mix: s, line: n })
    }),
    stack: pile,
  })
  const vid = d => d.kids ? V.get(d) ?? V.set(d, d.kids.some(c => vid(c.$))).get(d) : d.video
  const secs = n => `${+n.toFixed(3)} second${+n.toFixed(3) === 1 ? '' : 's'}`
  const own = d => {
    const all = d.out == null ? null : (d.out - d.in) / d.speed
    if (!d.cut || all == null || !(d.dur > all + 1e-9)) return d.dur ?? all
    note ??= lined(`for(${d.dur}) is longer than the trim, which lasts ${secs(all)}`, d.held)
    return all
  }
  const spans = d => {
    if (U.has(d)) return U.get(d)
    const k = d.kids.map(c => c.$), end = c => (c.at ?? 0) + c.shift + (len(c) ?? latest(c))
    const m = d.cat
      ? Math.max(k.filter(vid).reduce((a, c) => a + (len(c) ?? Math.max(latest(c), 5)), 0), ...k.filter(c => !vid(c)).map(end))
      : Math.max(0, ...k.map(end))
    return U.set(d, [m, m > 0 && (d.cat || d.loop > 1 || k.some(c => len(c) != null)) ? m : null]).get(d)
  }
  const latest = d => d.kids ? spans(d)[0] : 0
  const len = d => {
    const one = d.kids ? d.dur ?? spans(d)[1] : own(d), all = one * d.loop
    if (!d.cap) return one && all
    if (one && d.cap[0] > all + 1e-9) note ??= lined(`for(${d.cap[0]}) is longer than the ${d.loop} repeats, which last ${secs(all)}`, d.cap[1])
    return one ? Math.min(d.cap[0], all) : d.cap[0]
  }
  const each = (d, one, fill) => one ?? (d.cap ? d.cap[0] / d.loop : fill)
  const ends = (d, t, stop) => d.cap ? Math.min(stop, t + d.cap[0]) : stop
  const upto = (x, stop) => x > stop + 1e-9 ? stop : x
  const cut = (d, t, n, out) => {
    if (!d.matte) return
    const [m, how] = d.matte, id = ++N, k = out.length
    place(m, t + (m.at ?? 0) + m.shift, n, out, id, t + n)
    out.slice(k).forEach(c => (c.gain = 0, c.audio = false))
    return [id, how]
  }
  const veil = (veils, fade, from, to, seen) => fade?.some(f => f > 0) ? [...veils, [from, to, Math.min(fade[0], to - from), Math.min(fade[1], to - from), seen, fade[2]]] : veils
  const grow = (out, k, from, to, lead, tail, stop) => {
    for (const c of out.slice(k)) {
      const l = c.start < from + 1e-9 && c.start < stop - 1e-9 ? lead : 0, r = c.end > to - 1e-9 ? Math.min(tail, Math.max(stop - c.end, 0)) : 0, h = c.handles ?? [0, 0], spare = c.back ? r : l
      if (['video', 'sound'].includes(c.kind) && spare) c.in = Math.round((c.in - spare * c.speed) * 1e9) / 1e9
      if (l || r) c.cuts ??= [c.start, c.end]
      ;[c.start, c.end, c.handles] = [c.start - l, c.end + r, [h[0] + l, h[1] + r]]
    }
  }
  const script = c => c.cuts ? { __proto__: c, start: c.cuts[0], end: c.cuts[1] } : c
  const place = (d, t, fill, out, into = 0, stop = Infinity, veils = []) => {
    if (d.mix != null) throw new Error(lined(between, d.line))
    if (out.length > 1e5) throw new Error(lined('the script makes over 100000 clips: loop or repeat less', d.line))
    if (!d.kids) {
      if (d.pace) throw new Error(d.pace)
      const n = each(d, own(d), fill)
      stop = ends(d, t, stop)
      veils = veil(veils, d.whole, t, upto(t + d.loop * n, stop), true)
      for (let i = 0; i < d.loop && t + i * n < stop - 1e-9; i++) {
        const s = t + i * n, end = upto(t + (i + 1) * n, stop), lost = d.back ? (d.out == null ? n : (d.out - d.in) / d.speed) - (end - s) : 0
        out.push({ __proto__: base, ...d, in: lost > 1e-9 ? d.in + lost * d.speed : d.in, start: s, end, into, veils, matte: cut(d, s, upto(n, stop - s), out) })
      }
      return
    }
    const D = d.dur ?? spans(d)[1] ?? each(d, null, Math.max(latest(d), fill))
    stop = ends(d, t, stop)
    veils = veil(veils, d.whole, t, upto(t + d.loop * D, stop), true)
    for (let i = 0; i < d.loop && t + i * D < stop - 1e-9; i++) {
      const s = t + i * D, end = d.dur == null ? stop : upto(s + D, stop)
      if (d.kind) out.push({ __proto__: base, ...d, start: s, end: upto(s + D, stop), into, veils, matte: cut(d, s, upto(D, stop - s), out), id: ++N })
      const inner = d.kind ? N : into, under = d.kind ? veil(veils.map(v => [...v.slice(0, 4), false, ...v.slice(5)]), d.fade, s, upto(s + D, stop), false) : veils
      let p = 0, j = 0, joint
      const kids = d.kids.map(c => c.$), turns = kids.some(c => c.mix != null) && kids.flatMap((c, i) => c.mix == null && vid(c) ? [i] : [])
      const mix = (a, b) => kids.slice(a + 1, b).find(c => c.mix != null)
      for (const [i, c] of kids.entries()) {
        if (c.mix != null) continue
        const seq = d.cat && vid(c), o = (c.at ?? (seq ? p : 0)) + c.shift, n = len(c) ?? Math.max(latest(c), d.cat ? 5 : D - o)
        if (n <= 1e-9 && vid(c)) hint(`${c.label ?? 'a group'} starts at or after the end of its stack, so it is never seen: give it a length, like .for(2)`, c.line)
        if (!turns || !seq) {
          place(c, s + o, n, out, inner, end, under)
          if (seq) p += n
          continue
        }
        const a = mix(turns[j - 1] ?? -1, i), b = mix(i, turns[j + 1] ?? kids.length), next = kids[turns[j + 1]], k = out.length
        const [lead, tail] = [a ? j ? a.mix / 2 : a.mix : 0, b ? next ? b.mix / 2 : b.mix : 0], [l, r] = [j ? lead : 0, next ? tail : 0], from = s + o - l, to = s + o + n + r
        for (const [m, takes, room] of [[a, lead, n], [b, tail, n - lead]]) {
          if (takes > room + 1e-9) throw new Error(lined(`dissolve(${m.mix}) takes ${secs(takes)} of ${c.label ?? 'a group'}, which has ${secs(Math.max(room, 0))} to give: shorten the dissolve or lengthen the clip`, m.line))
        }
        place(c, s + o, n, out, inner, end, [...under, ...a ? [[from, to, a.mix, 0, true, soft, j ? joint : ++N]] : [], ...b ? [[from, to, 0, b.mix, true, soft, joint = ++N]] : []])
        if (l || r) grow(out, k, s + o, s + o + n, l, r, end)
        p += n
        j++
      }
    }
  }
  globalThis.__prep = src => {
    L = {}
    F = new Map()
    __assigns(src).forEach(([n, s]) => {
      const m = s.match(named)
      if (m) L[n] = m[1]
    })
    return code = __tag(src, made, bare, called)
  }
  const tail = () => __src.split('\n').findLastIndex(s => /^\s*[^\s/]/.test(s)) + 1 || 1
  const loose = () => {
    let q = ''
    return __src.split('\n').findIndex(s => {
      s = s.replace(/\\./g, '')
      for (let i = 0; i < s.length && (q || !s.startsWith('//', i)); i++) q = q ? s[i] === q ? '' : q : '"\'`'.includes(s[i]) ? s[i] : ''
      return q && q !== '`'
    }) + 1
  }
  globalThis.__late = (m, most) => {
    const [top, ...stack] = m.split('\n'), [, n, col] = m.match(/\n.*script:(\d+):(\d+)/) ?? m.match(/script:(\d+):(\d+)/) ?? []
    if (!n && nested[1] && /^RuntimeLimitError: .*(recursive calls|stack size)/.test(top)) return lined(`cat and stack are nested ${nested[0]} deep, more than Origami can place: collect the clips in a list and pass it to one cat or stack`, nested[1])
    const head = top.replace(/ \((unknown at |script:|native\)).*/, '').replace(/^Error: /, '')
      .replace(/^RuntimeLimitError.*loops.*/, `a loop ran more than ${most} million times, so the script was stopped: check that it can end`)
      .replace(/^RuntimeLimitError.*/, 'a function called itself too many times, so the script was stopped: check that it can end')
    const lines = f => __src.split('\n').flatMap((s, i) => f(s, i + 1) ? [i + 1] : []), only = l => l.length === 1 ? l[0] : 0
    const name = head.match(/^ReferenceError: (.+) is not defined$/)?.[1]
    if (name) {
      const row = __used(code, name, n, col), below = Object.keys(L).find(l => L[l] === name && +l > row)
      return !row ? head : below ? `line ${row}: ${name} is defined below, on line ${below}; a clip can only follow one defined above it` : `line ${row}: ${head}`
    }
    const [, slip, spot] = head.match(/^(SyntaxError: .*) at line (\d+), col \d+$/) ?? []
    const rows = code.split('\n'), stale = /^TypeError: cannot convert/.test(head) && /^\s*at <main>/.test(stack[0]) && !/[.[]\s*$/.test([...rows[n - 1] ?? ''].slice(0, col - 1).join(''))
    const spins = /iteration loops/.test(top) && stack[0]?.includes('(script:')
    const row = /\bline \d/.test(head) && !slip ? 0 : /unterminated string/.test(head) ? loose() : /abrupt end/.test(head) ? tail() : spot ?? (spins ? only(lines(s => /(?<![.\w$])(for|while|do)(?![\w$])/.test(s))) : stale ? 0 : n)
    const [, host, odd] = head === 'TypeError: not a callable function' && [...code.split('\n')[n - 1] ?? ''].slice(0, col - 1).join('').match(/(['"`]|[\w$]*)\s*\.\s*([\w$]+)\s*$/) || []
    let v
    try {
      v = /['"`]/.test(host) ? '' : host ? peek(host) : undefined
    } catch {}
    const kind = typeof v === 'string' ? 'strings' : typeof v === 'number' ? 'numbers' : Array.isArray(v) ? 'arrays' : v != null && !v.$ ? host : v == null && gone[odd] ? 'strings' : ''
    const near = odd ? (kind ? methods(v ?? '') : Object.keys(ops)).map(m => [gap(odd.toLowerCase(), m.toLowerCase()), m]).filter(([g, m]) => g <= Math.min(2, m.length / 2)) : []
    const like = near.filter(([g]) => g === Math.min(...near.map(([g]) => g))).map(([, m]) => m).join(' or ')
    const swap = kind ? kind === 'strings' && gone[odd] : moved[odd]
    const why = swap ? `use ${swap}` : like ? `did you mean ${like}?` : 'check the spelling'
    const what = odd ? `${odd} ${kind ? `is not available on ${kind}` : 'is not a clip method'}: ${why}` : slip ?? head
    return row ? `line ${row}: ${what}` : what
  }
  const nil = say => (n, ...v) => {
    if (v.at(-1) == null) throw new Error(lined(say(v.at(-1)), n))
    return v.at(-1)
  }
  globalThis.__n = nil(() => "TypeError: cannot convert 'null' or 'undefined' to object")
  globalThis.__d = nil(v => `TypeError: Cannot destructure '${v}' value`)
  globalThis.__at = (f, n) => f[n] ?? f
  const frames = d => Math.max(1, Math.ceil(d * S.fps - 1e-6))
  const far = [], seen = new Map()
  let within = 0, units = 0, kid = false, took = false, checked = 0, rolled = false
  const dice = Math.random, clock = Date.now
  Math.random = () => (rolled = true, dice())
  Date.now = () => (rolled = true, clock())
  const fill = (c, v, d, from, to, s = []) => {
    for (let i = from; i < to; i++) s.push(v(i / S.fps, d, c.start + i / S.fps))
    return s
  }
  const check = () => {
    const [c, v, d, i, first] = far[checked++]
    if (!Object.is(fill(c, v, d, i, i + 1)[0], first)) throw new Error('a function of time gave another number the second time')
  }
  const piece = (c, v, d, from, to) => {
    const u = units++, turn = __claim(u)
    kid = turn > 1
    if (turn === 3) return []
    if (kid) {
      try {
        rolled = false
        __give(u, fill(c, v, d, from, to), rolled)
      } catch {
        __give(u)
      }
      return []
    }
    let s
    while (!turn && (s = __take(u, to - from, checked === far.length)) === null) check()
    took ||= !!s
    rolled ||= !!s?.rolled
    if (!s) {
      s = fill(c, v, d, from, to)
      __give(u)
      checked = 0
    }
    far.push([c, v, d, from, s[0]])
    return s
  }
  const apart = (c, v, n, d) => {
    const s = []
    for (let i = 0; i < n; i += 128) s.push(piece(c, v, d, i, Math.min(i + 128, n)))
    return kid ? undefined : s.length > 1 ? s.flat() : s[0]
  }
  const leaps = (c, v, d, kept, s) => {
    const at = x => {
      try {
        return v(x / S.fps, d, c.start + x / S.fps)
      } catch {}
    }
    within++
    try {
      return __leaps(kept).flatMap(i => {
        let lo = i, hi = i + 1, low = s ? s[lo] : at(lo), high = s ? s[hi] : at(hi)
        for (let k = 0; k < 4; k++) {
          const m = (lo + hi) / 2, mid = at(m), gap = Math.abs(high - low)
          if (Math.abs(mid - low) >= Math.abs(high - mid)) [hi, high] = [m, mid]
          else [lo, low] = [m, mid]
          if (!(Math.abs(high - low) * 4 >= gap * 3)) return []
        }
        return [hi]
      })
    } finally {
      within--
    }
  }
  const sample = (c, v, deep) => {
    const s = taken(c, v, deep), h = c.handles
    if (!h || !Array.isArray(s)) return s
    const lead = h[0], tail = h[1]
    const n = frames(c.end - c.start), past = x => x + aside + frames(DAY)
    return [s[0], s[1], [...lead ? [-past(0)] : s[2]?.filter(x => x < 0) ?? [], ...s[2]?.filter(x => x >= 0 && x <= n - 1) ?? [], ...tail ? [past(n - 1)] : s[2]?.filter(x => x > n - 1) ?? []]]
  }
  const taken = (c, v, deep) => {
    if (typeof v !== 'function') return v
    const d = c.end - c.start, n = frames(d)
    if (n > 1e7) throw new Error(lined('a value that moves for over 10 million frames is too long: shorten the clip or lower the fps', v.line))
    if (kid && !within && v[run]) return 0
    const own = !within && !v[run] && __split() && (v[same] ?? v), had = own && seen.get(own)
    const was = had && (had.get ? had.get(`${c.start} ${c.end}`) : had[4] === c.start && had[5] === c.end && had)
    if (was) {
      units += Math.ceil(n / 128)
      if (kid) return 0
      far.push([c, v, d, 0, was[1]], [c, v, d, n >> 1, was[2]], [c, v, d, n - 1, was[3]])
      took = true
      if (was[0] === false) return v.held?.(was[1]) ?? was[1]
      if (deep) was[6] ??= leaps(c, v, d, was[0])
      return deep && was[6].length ? [v.line, __keep(was[0]), was[6]] : [v.line, __keep(was[0])]
    }
    let s
    if (!within) __sampling(v.line)
    rolled = false
    within++
    try {
      s = !v[run] && within === 1 ? apart(c, v, n, d) : v[run] ? v[run](n, d, c.start) : []
      if (s) fill(c, v, d, s.length, n, s)
    } finally {
      within--
    }
    const kept = s && __keep(s)
    let marks = s?.[jump]
    if (deep && (v[between] || !v[run]) && !rolled && typeof kept === 'number') marks = [...marks?.filter(x => x < 0) ?? [], ...leaps(c, v[between] ?? v, d, kept, s), ...marks?.filter(x => x > n - 1) ?? []]
    if (own && !rolled) {
      const e = [kept, s?.[0], s?.[n >> 1], s?.[n - 1], c.start, c.end, deep ? marks : undefined]
      if (!had) seen.set(own, e)
      else (had.get ? had : seen.set(own, new Map([[`${had[4]} ${had[5]}`, had]])).get(own)).set(`${c.start} ${c.end}`, e)
    }
    if (!s) return 0
    if (kept === undefined) throw new Error(lined('a function of time must return a number', v.line))
    if (!deep) marks = marks?.filter(x => x >= 0 && x <= n - 1)
    return kept === false ? v.held?.(s[0]) ?? s[0] : marks?.length ? [v.line, kept, marks] : [v.line, kept]
  }
  const drawn = (c, v) => typeof v === 'function' ? sample(c, v) : Array.isArray(v) ? v.map(x => drawn(c, x)) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, drawn(c, x)])) : v
  const unless = (v, d) => v === d ? undefined : v, zeros = a => a.every(v => v === 0) ? undefined : a
  const dims = (c, mixed) => {
    const on = c.veils?.filter(([from, to, a, b, seen, bend]) => (bend === soft) === mixed && (seen && c.video || c.audio && c.gain > 0 || mixed && (c.kind === 'camera' || c.kind === 'light')) && (c.start < from + a - 1e-9 || c.end > to - b + 1e-9))
    return on?.length ? on.map(([from, to, a, b, seen, bend, id]) => [from - c.start, to - c.start, a, b, seen, mixed ? id : bend]) : undefined
  }
  const ir = (o, z) => {
    const c = script(o)
    const deep = S.shutter > 0 && (c.depth != null || ['camera', 'model', 'light'].includes(c.kind))
    const scale = sample(c, c.scale, deep), pos = c.pos?.map(v => v == null ? null : sample(c, v, deep)), opacity = sample(c, c.opacity), rotate = sample(c, c.rotate, deep), shown = sample(c, c.shown)
    const parts = c.parts?.map(p => ({ from: p.from, to: p.to, opacity: sample(c, p.opacity), x: sample(c, p.x), y: sample(c, p.y), scale: sample(c, p.scale), rotate: sample(c, p.rotate) })), points = c.points?.map(q => q.map(v => sample(c, v))), fx = c.fx?.map(f => drawn(c, f))
    const depth = c.depth == null ? undefined : sample(c, c.depth, deep), pitch = sample(c, (c.aim ? c.rotateX : tilt(c)) ?? 0, deep), yaw = sample(c, c.rotateY ?? 0, deep), bones = kid ? undefined : rig(c)
    const dash = c.dash?.map(v => sample(c, v)), focus = c.focus == null ? undefined : sample(c, c.focus, deep), aim = c.aim?.map(v => sample(c, v, deep))
    const size = c.fov ? 18 * W[1] / W[0] / Math.tan(c.fov / 2) : c.size ?? (c.kind === 'text' ? Math.min(...W) * 44 / 1080 : 0)
    if (kid && !within) return
    return {
      line: c.line, kind: c.kind, src: unless(c.src, ''), w: unless(c.kind === 'group' ? W[0] : c.w ?? 0, 0), h: unless(c.kind === 'group' ? W[1] : c.h ?? 0, 0), id: unless(c.id, 0), into: unless(c.into, 0), start: unless(o.start, 0), end: o.end, src_in: unless(c.in, 0), speed: unless(c.speed, 1), reverse: c.back || undefined, z: unless(z, 0),
      scale: unless(scale, 1), pos, gain: unless(c.gain, 1), fade: zeros(c.fade.slice(0, 2).map(f => Math.min(f, c.end - c.start))), bend: c.fade[2], veils: dims(o, false), dissolves: dims(o, true), handles: c.handles, label: c.label, home: unless(c.home, 0), col: unless(c.col ?? 0, 0), total: unless(c.total ?? 0, 0),
      video: unless(c.video, true), audio: unless(c.audio, false), size: unless(size, 0), color: unless(c.color ?? '', ''), font: unless(c.font ?? '', ''), face: c.face, grade: c.grade,
      radius: unless(c.radius ?? 0, 0), ends: zeros(c.ends ?? [0, 0, 0, 0]), background: unless(c.background ?? '', ''), outline: unless(c.outline ?? '', ''), outline_width: c.outline ? c.outlineWidth ?? size / 16 : undefined, align: unless(c.align ?? '', ''), wrap: unless((c.wrap ?? 0) * W[0], 0),
      opacity: unless(opacity, 1), rotate: unless(rotate, 0), shown: unless(shown, 1),
      parts,
      blend: unless(c.blend ?? '', ''), step: unless(c.step ?? 0, 0), matte: c.matte, native: c.native, points, curve: c.curve,
      fx, depth, pitch: unless(pitch, 0), yaw: unless(yaw, 0), rig: bones,
      closed: c.closed, dash, focus, aperture: c.aperture, aim, mid: c.mid, far: pos?.some(v => Math.abs(v) >= 10) ? c.pos.line : undefined, light: c.light, animation: c.animation,
      lamp: c.lamp, power: unless(c.power ?? 0, 0), shadow: c.shadow, darkness: unless(c.darkness ?? 0, 0), diffusion: unless(c.diffusion ?? 0, 0), inner: unless(c.inner ?? 0, 0), casts: c.casts, accepts: c.accepts,
    }
  }
  const joints = new Map()
  const rig = c => {
    const out = [], when = `${nearest(c.start)} ${frames(c.end - c.start)} ${c.handles?.map(h => h > 0)}`
    for (let p = c.parent; p; p = p.parent) {
      const box = joints.get(p) ?? joints.set(p, new Map()).get(p), was = box.get('still') ?? box.get(when)
      if (was) {
        const [j, moves] = was
        out.push(moves.length ? { ...j, ...Object.fromEntries(moves.map(k => [k, [j[k][0], __keep(j[k][1]), ...j[k].slice(2)]])) } : j)
        continue
      }
      const seeks = ['x', 'y', 'depth', 'scale', 'rotate', 'rotateX', 'rotateY'].map(k => read(p, k, true)), [x, y, z, scale, rotate, pitch, yaw] = seeks
      const from = script(Q.get(p.id) ?? { start: 0 }).start, held = f => {
        within++
        const v = f.steady && f(from)
        within--
        return Number.isFinite(v) ? v : sample(c, Object.assign((t, d, T) => f(T), { line: p.line, [run]: (n, d, from) => f.all(n, from), [between]: (t, d, T) => f.fine(T) }), S.shutter > 0)
      }
      const j = { x: held(x), y: held(y), z: held(z), at: [x(from), y(from), z(from)], scale: held(scale), rotate: held(rotate), pitch: held(pitch), yaw: held(yaw) }
      box.set(seeks.every(f => f.steady) ? 'still' : when, [j, Object.keys(j).filter(k => k !== 'at' && Array.isArray(j[k]))])
      out.push(j)
    }
    return out.length ? out : undefined
  }
  const read = (d, k, mid) => {
    if (!R.has(d)) R.set(d, {})
    return R.get(d)[[k, !mid]] ??= reader(d, k, mid)
  }
  const extent = (d, n, scale, axis) => {
    within++
    try {
      return __measure(JSON.stringify(ir({ __proto__: base, ...d, start: 0, end: n, cuts: null, scale, pos: null, opacity: 1, rotate: 0, shown: 1, parts: null, outline: '', parent: null, depth: null, rotateX: 0, rotateY: 0 }, 0)), ...W, axis)
    } finally {
      within--
    }
  }
  const pileUp = () => {
    let up = []
    for (const c of P.filter(c => c.cue && c.video && c.pos === low && !c.mid && c.depth == null && !c.parent && typeof c.scale === 'number').sort((a, b) => a.start - b.start)) {
      up = up.filter(o => o.end > c.start + 1e-6)
      const near = up.filter(o => o.into === c.into), tall = o => o.tall ??= extent(o, o.end - o.start, o.scale, 1) / W[1]
      let y = low[1], hit
      while (y > 0 && (hit = near.find(o => y < o.pos[1] + tall(o) - 1e-9 && o.pos[1] < y + tall(c) - 1e-9))) y = hit.pos[1] - tall(c)
      if (y <= 0) continue
      if (y < low[1]) c.pos = [null, y]
      up.push(c)
    }
  }
  const reader = (d, k, mid) => {
    const s = script(Q.get(d.id) ?? { start: 0, end: own(d) ?? D }), n = s.end - s.start, seen = [], runs = {}
    const get = (v, j) => num(v, j / S.fps, n, s.start + j / S.fps)
    const i = ['x', 'y'].indexOf(k), v = i < 0 ? (k === 'rotateX' ? tilt(d) : d[k]) : d.pos?.[i], eager = v?.[calm] === true || v?.[calm] === 'drawn' && (s.video || s.gain > 0)
    const flat = ['empty', 'camera', 'model', 'light'].includes(d.kind), steady = typeof v !== 'function' && (i < 0 || flat || typeof d.scale !== 'function')
    let all, centre, known = [0, 0]
    const middle = () => {
      const all = d.kind === 'path' ? across(d, i) : [0.5]
      return d.kind === 'line' ? (d.ends[i] + d.ends[i + 2]) / 2 : (Math.min(...all) + Math.max(...all)) / 2
    }
    const half = j => {
      if (flat) return 0
      if (!M.has(d)) {
        const top = Math.max(...Array.from({ length: frames(n) }, (_, j) => get(d.scale, j)))
        M.set(d, [top, [0, 1].map(a => extent(d, n, top, a))])
      }
      const m = M.get(d)
      return m[1][i] * get(d.scale, j) / m[0] / 2 / W[i]
    }
    const seated = (own, j) => i < 0 || !mid === !d.mid ? own : mid ? own + half(j) : own - half(j)
    const look = j => {
      const own = eager ? (all ??= v[run](frames(n), n, s.start))[j] : v != null ? get(v, j) : null
      if (i < 0) return own ?? 0
      centre ??= middle()
      return own == null ? mid ? centre : centre - half(j) : seated(own, j)
    }
    const shown = F => {
      const j = Math.min(Math.max(F - nearest(s.start), 0), frames(n) - 1)
      return seen[j] ??= look(j)
    }
    const slice = (count, first) => {
      const near = f => Math.min(Math.max(f, 0), frames(n) - 1), a = near(first), b = near(first + count - 1)
      if (a < known[0] || b >= known[1]) {
        for (let j = a; j <= b; j++) seen[j] ??= look(j)
        known = a <= known[1] && b >= known[0] ? [Math.min(a, known[0]), Math.max(b + 1, known[1])] : [a, b + 1]
      }
      const early = Math.min(Math.max(-first, 0), count - 1)
      return Array(early).fill(seen[a]).concat(seen.slice(a, b + 1), Array(count - early - (b - a + 1)).fill(seen[b]))
    }
    const rests = () => {
      const m = typeof v === 'function' && v[run] ? (all ??= v[run](frames(n), n, s.start))[jump] ?? [] : []
      return [m[0] < 0, m.at(-1) > frames(n) - 1]
    }
    const walk = (count, from, lag) => {
      const F = nearest(from) - lag.reduce((a, b) => a + b, 0) * S.fps, first = F - nearest(s.start), at = i => shown(Math.round(F + i + 1e-6))
      const got = lag.length ? Array.from({ length: count }, (_, i) => at(i)) : slice(count, first)
      const before = first < 1e-6 ? rests()[0] : at(-1) === at(0), after = first + count > frames(n) - 1e-6 ? rests()[1] : at(count) === at(count - 1)
      return Object.assign(got, { [jump]: [...before ? [-aside] : [], ...after ? [count - 1 + aside] : []] })
    }
    const fine = T => {
      const j = Math.min(Math.max(T * S.fps - nearest(s.start), 0), frames(n) - 1)
      return typeof v === 'function' && !eager ? seated(get(v, j), j) : NaN
    }
    return Object.assign(T => shown(nearest(T)), { steady, fine, all: (n, from, lag = []) => runs[[n, from, lag]] ??= walk(n, from, lag) })
  }
  globalThis.__out = r => {
    if (!r || !r.$) throw new Error(`line ${tail()}: script must end with a clip`)
    const root = r.$
    place(root, 0, len(root) ?? 5, P)
    Q = new Map(P.map(c => [c.id, c]).reverse())
    R.clear()
    roads.clear()
    M.clear()
    joints.clear()
    P = P.filter(c => c.video || c.audio || c.gain > 0)
    const shows = P.filter(c => c.video || c.gain > 0)
    const late = P.find(c => !(c.start >= -DAY && c.end <= DAY))
    if (late) throw new Error(`line ${late.line}: ${late.label} would end more than 24 hours in`)
    const first = P.find(c => c.kind === 'video' && c.w)
    W = (S.size ?? (first ? [first.w, first.h] : [1920, 1080])).map(even)
    D = Math.max(0, ...(shows.length ? shows : P).map(c => c.end))
    pileUp()
    const clips = P.map(ir)
    if (kid) return ''
    __sampling(0)
    while (took && checked < far.length) check()
    for (const c of P) {
      if (note != null || c.kind !== 'model' || !(c.in > 0)) continue
      try {
        const a = JSON.parse(__model(c.src, 'model', 0, S.fps, c.animation ?? '')).animations.find(x => !c.animation || x.name === c.animation)
        if (a && c.in >= a.seconds) note = lined(`trim starts ${c.in} seconds in, but the animation of ${c.label} ends at ${a.seconds} seconds: it holds its last pose`, c.line)
      } catch {}
    }
    const tl = { fps: S.fps, size: W, duration: D, preview: S.preview, proxy: S.proxy, shutter: S.shutter, note, clips }
    return __json(tl) ?? JSON.stringify(tl)
  }
  for (const k of ['__prep', '__late', '__out', '__n', '__d', '__at', '__used', '__probe', '__read', '__file', '__model', '__lut', '__font', '__measure', '__assigns', '__tag', '__plain', '__dots', '__ramp', '__bezier', '__keep', '__json', '__claim', '__give', '__take', '__sampling', '__split']) Object.defineProperty(globalThis, k, { writable: false, configurable: false })
})()
