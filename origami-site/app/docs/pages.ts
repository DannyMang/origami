import { Marked } from "marked";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { cache } from "react";

const docs = join(process.cwd(), "../docs");
const [sources, media] = ["pages", "media"].map((d) => join(docs, d));
const out = join(process.cwd(), "public/docs");
const videos = join(out, "video");
const cli = join(docs, "../origami-engine/target/release/origami");
const script = join(media, ".example.js");
const draft = join(media, ".example.mp4");
const lock = join(media, ".render.lock");
const pause = new Int32Array(new SharedArrayBuffer(4));

const hash = (...parts: (string | Uint8Array)[]) =>
  parts
    .reduce((h, p) => h.update(p), createHash("sha256"))
    .digest("hex")
    .slice(0, 16);
const escape = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const player = (src: string, label = "", poster = "") =>
  `<video controls muted loop playsinline ${poster ? `preload="none" poster="/docs/${poster}"` : `preload="metadata"`} src="/docs/${src}" aria-label="${escape(label)}"></video>`;

const stale = () => {
  try {
    process.kill(Number(readFileSync(lock, "utf8")) || process.pid, 0);
    return false;
  } catch (e) {
    return (e as NodeJS.ErrnoException).code === "ESRCH";
  }
};

const alone = (run: () => void) => {
  for (;;) {
    try {
      writeFileSync(lock, String(process.pid), { flag: "wx" });
      break;
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== "EEXIST") throw e;
      if (stale()) rmSync(lock, { force: true });
      else Atomics.wait(pause, 0, 0, 100);
    }
  }
  try {
    run();
  } finally {
    rmSync(lock, { force: true });
  }
};

const encode = (code: string, files: string[]) => {
  const start = performance.now();
  writeFileSync(script, code);
  const run = spawnSync(cli, ["render", script, draft]);
  rmSync(script);
  rmSync(join(media, "origami.lock"), { force: true });
  if (run.status) {
    rmSync(draft, { force: true });
    throw new Error(`render failed:\n\n${code}\n\n${run.stderr.toString().trim()}`);
  }
  const [mp4, jpg] = files.map((f) => join(media, "." + f));
  const web = spawnSync("ffmpeg", [
    ...["-v", "error", "-y", "-i", draft],
    ...["-map", "0:v", "-map", "0:a?", "-c:v", "libx264", "-crf", "26", "-preset", "slow", "-pix_fmt", "yuv420p"],
    ...["-c:a", "aac", "-b:a", "96k", "-movflags", "+faststart", mp4],
    ...["-map", "0:v", "-vf", "thumbnail=300", "-frames:v", "1", "-q:v", "5", jpg],
  ]);
  rmSync(draft);
  if (web.status) {
    rmSync(mp4, { force: true });
    rmSync(jpg, { force: true });
    throw new Error(`encoding failed:\n\n${code}\n\n${web.stderr.toString().trim()}`);
  }
  files.forEach((f) => renameSync(join(media, "." + f), join(videos, f)));
  console.log(`rendered ${files[0]} in ${((performance.now() - start) / 1000).toFixed(1)}s`);
};

export type Page = { slug: string[]; href: string; title: string; name: string; links: string[]; body: string };

export const pages = cache(() => {
  const inputs = hash(
    readFileSync(cli),
    ...readdirSync(media, { recursive: true, withFileTypes: true })
      .filter((e) => e.isFile())
      .map((e) => relative(media, join(e.parentPath, e.name)))
      .filter((f) => f !== "origami.lock" && !f.split("/").some((s) => s.startsWith(".")))
      .sort()
      .flatMap((f) => [f, readFileSync(join(media, f))]),
  );
  const used = new Set<string>();

  const render = (code: string) => {
    const name = hash(inputs, code);
    const files = [name + ".mp4", name + ".jpg"];
    files.forEach((f) => used.add(f));
    const cached = () => files.every((f) => existsSync(join(videos, f)));
    if (!cached())
      alone(() => {
        if (!cached()) encode(code, files);
      });
    return name;
  };

  let page: Page;
  const marked = new Marked({
    walkTokens(token) {
      if (token.type === "link") token.href = token.href.replace(/^([\w-]+)\.html/, "/docs/$1");
    },
    renderer: {
      heading({ tokens, depth, text }) {
        if (depth > 2) return false;
        const html = this.parser.parseInline(tokens);
        const id = text.toLowerCase().replace(/\W+/g, "-");
        if (depth === 1) Object.assign(page, { title: html, name: text });
        else page.links.push(`<a href="#${id}">${html}</a>`);
        return `<h${depth} id="${id}">${html}</h${depth}>\n`;
      },
      table({ header, rows }) {
        const row = (cells: string[]) => `<tr>${cells.join("")}</tr>`;
        const head = row(header.map((c) => `<th>${this.parser.parseInline(c.tokens)}</th>`));
        const body = rows.map((r) =>
          row(r.map((c, i) => `<td data-label="${escape(header[i].text)}">${this.parser.parseInline(c.tokens)}</td>`)),
        );
        return `<table><thead>${head}</thead><tbody>${body.join("")}</tbody></table>\n`;
      },
      code({ text, lang }) {
        const pre = `<div class="snippet"><pre><code>${escape(text)}</code></pre><button type="button" aria-label="Copy code"><span></span><span></span></button></div>\n`;
        if (lang !== "origami") return pre;
        const name = render(text);
        return pre + player(`video/${name}.mp4`, "", `video/${name}.jpg`) + "\n";
      },
      image({ href, text }) {
        if (!href.startsWith("media/") || href.split("/").includes(".."))
          throw new Error(`images must be under media/: ${href}`);
        mkdirSync(dirname(join(out, href)), { recursive: true });
        cpSync(join(docs, href), join(out, href));
        return /\.(mp4|webm|mov)$/.test(href)
          ? player(href, text)
          : `<img src="/docs/${href}" alt="${escape(text)}">`;
      },
    },
  });

  mkdirSync(videos, { recursive: true });
  const site = readdirSync(sources)
    .sort()
    .map((f, i) => {
      const slug = i ? [f.replace(/^\d+-|\.md$/g, "")] : [];
      page = { slug, href: ["/docs", ...slug].join("/"), title: "", name: "", links: [], body: "" };
      page.body = marked.parse(readFileSync(join(sources, f), "utf8")) as string;
      return page;
    });
  for (const f of readdirSync(videos)) if (!used.has(f)) rmSync(join(videos, f));
  return site;
});
