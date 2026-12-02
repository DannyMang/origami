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

const hash = (...parts: (string | Uint8Array)[]) =>
  parts
    .reduce((h, p) => h.update(p), createHash("sha256"))
    .digest("hex")
    .slice(0, 16);
const escape = (s: string) =>
  s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const player = (src: string, label = "") =>
  `<video controls muted loop playsinline preload="metadata" src="/docs/${src}" aria-label="${escape(label)}"></video>`;

export type Page = { slug: string[]; href: string; title: string; name: string; links: string[]; body: string };

export const pages = cache(() => {
  const inputs = hash(
    readFileSync(cli),
    ...readdirSync(media, { recursive: true, withFileTypes: true })
      .filter((e) => e.isFile())
      .map((e) => relative(media, join(e.parentPath, e.name)))
      .filter((f) => !f.split("/").some((s) => s.startsWith(".")))
      .sort()
      .flatMap((f) => [f, readFileSync(join(media, f))]),
  );
  const used = new Set<string>();

  const render = (code: string) => {
    const name = hash(inputs, code) + ".mp4";
    used.add(name);
    if (existsSync(join(videos, name))) return name;
    const start = performance.now();
    writeFileSync(script, code);
    const run = spawnSync(cli, ["render", script, draft]);
    rmSync(script);
    rmSync(join(media, "origami.lock"), { force: true });
    if (run.status) {
      rmSync(draft, { force: true });
      throw new Error(`render failed:\n\n${code}\n\n${run.stderr.toString().trim()}`);
    }
    renameSync(draft, join(videos, name));
    console.log(`rendered ${name} in ${((performance.now() - start) / 1000).toFixed(1)}s`);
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
      code({ text, lang }) {
        const pre = `<pre><code>${escape(text)}</code></pre>\n`;
        return lang === "origami" ? pre + player("video/" + render(text)) + "\n" : pre;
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
