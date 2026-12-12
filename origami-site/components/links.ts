import { readFileSync } from "node:fs";
import { join } from "node:path";

export const links = {
  download: "/download",
  dmg: "https://origami.video/Origami.dmg",
  docs: "/docs",
  changelog: "/docs/changelog",
  privacy: "/docs/privacy",
  github: "https://github.com/DannyMang/origami",
  install: "/docs/start",
  author: "https://x.com/DanielUng19",
  language: "/docs/methods",
  cli: "/docs/basics",
  help: "/docs/troubleshooting",
  contact: "mailto:support@origami.video",
  license: "https://github.com/DannyMang/origami/blob/main/LICENSE",
};

export const version = "v" + JSON.parse(readFileSync(join(process.cwd(), "../latest.json"), "utf8")).version;
