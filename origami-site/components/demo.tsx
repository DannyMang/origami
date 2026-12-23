"use client";

import { useEffect, useRef, useState, type ReactNode } from "react";
import { Clip } from "./clip";

const looks = [
  {
    name: "misprint",
    prompt: "make it a misprinted comic: CMYK dots, plates off register",
    reply: "four ink plates through dot screens, out of register",
    code: `function screened(keep, weight, pitch, angle) {
  return stack(channel(keep, weight),
    dots(pitch, angle).blend("multiply")).merge()
}

const black = src.duotone("#000000", "#ffffff")
  .curve("luma",
    [[0, 0], [0.12, 0.1], [0.2, 0.9], [1, 1]])

stack(
  color(paper).for(len),
  plate("#ffe100", screened("blue", 0.0722, 8, 0),
    0.14, 0.002, 0.006, 0),
  plate("#ff2f92", screened("green", 0.7152, 8, 75),
    0.17, 0.006, -0.004, 1),
  plate("#00a5e3", screened("red", 0.2126, 8, 15),
    0.2, -0.006, 0.003, 2),
  plate("#1b1722", black, 0.5, -0.001, -0.002, 3),
  color("#ffffff").for(len)
    .fractal({ scale: 500, seed: 3 })
    .levels(0.1, 0.6).opacity(0.1).blend("multiply"),
  ...edge,
).merge().noise(0.07, (t) => t * 12)`,
  },
  {
    name: "ink",
    prompt: "now ink it: black shadows, cross-hatching, on twos",
    reply: "ink and two hatch layers, wobbling at 12 fps",
    code: `const solid = grey.blur(1.5).levels(0.27, 0.3)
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
).merge()
  .displace({ amount: 3, size: 26,
    seed: (t) => t * 12 })
  .scale(1.03)
  .fps(12)`,
  },
  {
    name: "marks",
    prompt: "go full comic cover: speed lines and an impact burst",
    reply: "flat colour, drawn marks, a scribbled outline",
    code: `function scribble(amount, offset) {
  return stack(flat(ink, outer, "luma"))
    .merge()
    .matte(inner, "lumaInverted")
    .displace({ amount, size: 60,
      seed: (t) => t * 15 + offset })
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
  cat(drawing(), drawing(), drawing()).merge()
    .loop(20).matte(outer, "lumaInverted"),
  scribble(5, 0),
  scribble(9, 40),
)`,
  },
].map((look) => ({ ...look, code: look.code.split("\n") }));

const token = /("[^"]*")|\b(const|function|return)\b|\b([A-Za-z_]\w*)(?=\()|(-?\b\d+(?:\.\d+)?\b)/g;

function paint(line: string) {
  const parts: ReactNode[] = [];
  let at = 0;
  for (const match of line.matchAll(token)) {
    const name = match[1] ? "tok-s" : match[2] ? "tok-k" : match[3] ? "tok-f" : "tok-n";
    parts.push(
      line.slice(at, match.index),
      <span key={match.index} className={name}>
        {match[0]}
      </span>,
    );
    at = match.index + match[0].length;
  }
  parts.push(line.slice(at));
  return parts;
}

const ruler = ["0:00", "0:01", "0:02", "0:03", "0:04"];

export function Demo() {
  const frame = useRef<HTMLDivElement>(null);
  const [shown, setShown] = useState(0);
  const [asked, setAsked] = useState(0);
  const [typed, setTyped] = useState(looks[0].prompt.length);
  const [written, setWritten] = useState(0);
  const [lines, setLines] = useState(looks[0].code.length);

  useEffect(() => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let look = 0;
    let count = 0;
    let timer = window.setTimeout(ask, 3500);
    function ask() {
      look = (look + 1) % looks.length;
      count = 0;
      setAsked(look);
      setTyped(0);
      timer = window.setTimeout(type, 400);
    }
    function type() {
      count += 1;
      setTyped(count);
      if (count < looks[look].prompt.length) timer = window.setTimeout(type, 32);
      else {
        count = 0;
        timer = window.setTimeout(write, 350);
      }
    }
    function write() {
      setWritten(look);
      setLines(count);
      count += 1;
      if (count <= looks[look].code.length) timer = window.setTimeout(write, 45);
      else {
        setShown(look);
        timer = window.setTimeout(ask, 4500);
      }
    }
    return () => clearTimeout(timer);
  }, []);

  useEffect(() => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const video = frame.current!.children[shown] as HTMLVideoElement;
    video.currentTime = 0;
    video.play().catch(() => {});
  }, [shown]);

  const before = looks[(asked + looks.length - 1) % looks.length];

  return (
    <div className="demo" aria-hidden="true">
      <div className="demo-stage">
        <div className="editor">
          <div className="editor-title">
            <span className="editor-dots">
              <i />
              <i />
              <i />
            </span>
            first-tracks <span className="dim">/ main</span>
          </div>

          <div className="editor-left">
            <div className="editor-tab">
              <span>Program</span>
            </div>
            <div className="editor-preview">
              <div ref={frame} className="editor-frame">
                {looks.map((look, index) => (
                  <Clip key={look.name} name={look.name} className={index === shown ? "on" : undefined} />
                ))}
              </div>
            </div>
            <div className="editor-bar">
              Timeline
              <span className="editor-play" />
              <span className="dim">00:00:02:00 / 0:04.00</span>
            </div>
            <div className="editor-ruler">
              {ruler.map((t) => (
                <span key={t}>{t}</span>
              ))}
            </div>
            <div className="tracks">
              <div className="track track-tall">
                <span>V1</span>
                <div className="clip clip-video">carve</div>
              </div>
              <div className="track">
                <span>A1</span>
                <div className="clip clip-audio">carve</div>
              </div>
            </div>
          </div>

          <div className="editor-right">
            <div className="editor-tab">
              edit.js <span className="dim">saved 11:29</span>
            </div>
            <pre className="code">
              <code>
                {looks[written].code.slice(0, lines).map((line, index) => (
                  <span key={index}>
                    {paint(line)}
                    {"\n"}
                  </span>
                ))}
              </code>
            </pre>
          </div>

          <div className="editor-status">
            -- MOUSE -- <span className="dim">carve.mp4 · 0:04</span>
          </div>

          <div className="term">
            <div className="term-title">
              <span className="editor-dots">
                <i />
                <i />
                <i />
              </span>
              ~/videos/first-tracks
            </div>
            <p className="dim">❯ {before.prompt}</p>
            <p>
              <b>❯</b> {looks[asked].prompt.slice(0, typed)}
              <b>▍</b>
            </p>
            {written === asked && (
              <p>
                <i>●</i> Update(edit.js)
                {shown === asked && <span className="dim"> · {looks[asked].reply}</span>}
              </p>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
