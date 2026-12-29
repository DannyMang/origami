"use client";

import { useEffect, useRef } from "react";

const [cols, rows] = [104, 62];
const blades = [
  [340.89, 86.09, 320.99, 219.28, 215.59, 135.45],
  [445.59, 244.56, 320.29, 293.92, 340.2, 160.73],
  [360.7, 414.47, 255.31, 330.64, 380.6, 281.28],
  [171.11, 425.91, 191.01, 292.72, 296.41, 376.55],
  [66.41, 267.44, 191.71, 218.08, 171.8, 351.27],
  [151.3, 97.53, 256.69, 181.36, 131.4, 230.72],
].map((b) => b.map((v) => v - 256));

const inside = (x: number, y: number) =>
  blades.some(([ax, ay, bx, by, cx, cy]) => {
    const side = [
      (bx - ax) * (y - ay) - (by - ay) * (x - ax),
      (cx - bx) * (y - by) - (cy - by) * (x - bx),
      (ax - cx) * (y - cy) - (ay - cy) * (x - cx),
    ];
    return side.every((s) => s >= 0) || side.every((s) => s <= 0);
  });

const draw = (turn: number) => {
  const [cos, sin] = [Math.cos(-turn), Math.sin(-turn)];
  const row = (r: number) =>
    Array.from({ length: cols }, (_, c) => {
      const hits = [0.25, 0.75].flatMap((i) => [0.25, 0.75].map((j) => [c + i, r + j])).filter(([u, v]) => {
        const [x, y] = [(u / cols) * 400 - 200, (v / rows) * 400 - 200];
        return inside(x * cos - y * sin, x * sin + y * cos);
      });
      return " .:-="[hits.length];
    }).join("");
  return Array.from({ length: rows }, (_, r) => row(r)).join("\n");
};

export function Wheel() {
  const ref = useRef<HTMLPreElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let [at, turn, speed, then, frame] = [scrollY, 0, 0, 0, 0];
    const step = (now: number) => {
      const dt = Math.min(now - then, 50) / 1000;
      then = now;
      turn += speed * dt;
      speed *= Math.exp(-dt / 0.7);
      el.textContent = draw(turn);
      frame = Math.abs(speed) > 0.05 ? requestAnimationFrame(step) : 0;
    };
    const push = (by: number) => {
      if (el.getBoundingClientRect().top > innerHeight) return;
      speed = Math.max(-5, Math.min(5, speed + by * 0.0015));
      if (!frame) {
        then = performance.now();
        frame = requestAnimationFrame(step);
      }
    };
    const scroll = () => {
      push(scrollY - at);
      at = scrollY;
    };
    const wheel = (e: WheelEvent) => {
      if (e.deltaY > 0 && innerHeight + scrollY >= document.documentElement.scrollHeight - 2) push(e.deltaY);
    };
    addEventListener("scroll", scroll, { passive: true });
    addEventListener("wheel", wheel, { passive: true });
    return () => {
      removeEventListener("scroll", scroll);
      removeEventListener("wheel", wheel);
      cancelAnimationFrame(frame);
    };
  }, []);
  return (
    <pre ref={ref} className="footer-wheel" aria-hidden="true">
      {draw(0)}
    </pre>
  );
}
