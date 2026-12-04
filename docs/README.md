# Origami docs

Each Markdown file in `pages/` becomes one page under `/docs` of the Next.js site in `../origami-site`, which renders them with `app/docs/pages.ts`.

## Work on them

```
cargo build --release --manifest-path ../origami-engine/Cargo.toml
cd ../origami-site
bun install
bun dev
```

Open http://localhost:3000/docs and refresh after an edit. Needs ffmpeg.

## Deploy

The site at https://origami.video is static and hosted on Cloudflare. The landing page in `../origami-site` is its front page and these docs are under `/docs/`. Build it on a Mac, because the examples are rendered with the CLI and ffmpeg, then upload it:

```
bun run deploy
```

The deploy builds the landing page and the docs into `../origami-site/out`, copies `../latest.json` and `_redirects` there, and uploads `../origami-site/out`. The version shown on the landing page and the download page is read from `../latest.json` when the site is built, so it always matches the feed that is uploaded with it. `_redirects` sends the addresses the docs had before they moved under `/docs/` to the new ones.

The site is where people download Origami and where the app checks for a newer version, by reading `latest.json`. The deploy uploads `../dist/Origami.dmg` to the R2 bucket `origami-downloads`, because the dmg is larger than the 25 MiB a static file here may be; `worker.ts` serves any address that is not a file of the site from that bucket. The deploy stops if `../dist/Origami.dmg` is missing, so run `../bundle.sh` or `../release.sh` first.

## Add a page

Add `pages/NN-name.md`. It is served at `/docs/name`; the first file in filename order is `/docs`. `#` is the page title in the left nav, `##` is a link in the "On this page" list on the right.

## Add a code block

A `js` fence is shown as code only.

    ```js
    clip.trim(90, 95)
    ```

## Add a runnable example

An `origami` fence is shown as code, rendered with the CLI, and its video is placed under the code. It must be a complete script. Paths resolve from `media/`. The clips in `media/clips/` and `media/valley.jpg` are free Pexels media under the Pexels licence, listed under [Example footage](#example-footage), and `media/after-effects.jpg` is a screenshot of Adobe After Effects; everything else in `media/` was generated with ffmpeg or made by the author, and is under the repository's licence.

    ```origami
    video("clips/surf.mp4").trim(0, 2)
    ```

Renders are cached in `../origami-site/public/docs/video/` by a hash of the script, everything in `media/` and the CLI binary. Each render is re-encoded for the web with ffmpeg's libx264 and gets a poster frame, so a page loads only the posters until a video is played. A failed render fails the build.

Render with `bun run build` rather than `bun dev`: the dev server can run two renders at once through the same `.example.js` and file a video under the wrong example.

An example runs on the Mac that builds the site and can read any file there, and whatever it shows ends up in the published video. Review changes to `pages/` like code before building and deploying.

## Add a video

Image syntax with a video path under `media/`, relative to `docs/`. The file is copied into `../origami-site/public/docs/`; any other path fails the build.

    ![caption](media/clips/surf.mp4)

## Example footage

The examples use two free Pexels clips, 9 seconds each scaled to 640 by 360, and one photo cropped to 1280 by 720:

- `media/clips/waterfall.mp4`, from 0:04 of https://www.pexels.com/video/drone-footage-of-a-waterfall-8226944/
- `media/clips/surf.mp4`, from 0:03 of https://www.pexels.com/video/an-aerial-footage-of-surfers-on-the-sea-15271760/
- `media/valley.jpg`, https://www.pexels.com/photo/rocky-mountain-1867601/
