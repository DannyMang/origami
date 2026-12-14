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

## Search

`bun run build` in `../origami-site` exports the site and then runs [Pagefind](https://pagefind.app) over `out`, which writes the search index to `out/pagefind`. Only the article of each docs page is indexed. A page loads nothing from `/pagefind/` until the search field is focused. `bun dev` has no index, so the field there only says that search is available in the built site.

## Deploy

The site at https://origami.video is static and hosted on Cloudflare. The landing page in `../origami-site` is its front page and these docs are under `/docs/`. Build it on a Mac, because the examples are rendered with the CLI and ffmpeg, then upload it:

```
bun run deploy
```

The deploy (`deploy.sh`) builds the landing page, the docs and their search index into `../origami-site/out`, copies `../latest.json` and `_redirects` there, and uploads `../origami-site/out`. When the upload is done it asks the live site for the front page, the docs, `latest.json`, the disk image that file points to and the plugin feed, and fails if any of them does not answer or `latest.json` names another version. The version shown on the landing page and the download page is read from `../latest.json` when the site is built, so it always matches the feed that is uploaded with it. `_redirects` sends the addresses the docs had before they moved under `/docs/` to the new ones. The build reads the git-ignored `../.env` when it exists; page analytics is on only when that file sets `ORIGAMI_BEACON`, and the deploy says which.

The site is where people download Origami and where the app checks for a newer version, by reading `latest.json`. The deploy never uploads a disk image: the dmg is kept in object storage, which `worker.ts` serves for any address that is not a file of the site, and only `../image.sh publish` puts one there (see Release in `../CONTRIBUTING.md`). So the deploy refuses when:

- the branch is not `main` or the tree has changes: `--allow-any-tree` publishes it anyway;
- `../latest.json` names another version than the live `https://origami.video/latest.json`. A higher one is a release, which `../release.sh publish` does; `--allow-version-change` forces it. A lower one would withdraw a version, which `../rollback.sh` does; `--allow-version-downgrade` forces it. Either way the image of that version must already be stored.

The 3D plugin has its own feed, `plugins/3d.json`, which the deploy never touches: `../plugin.sh publish` uploads it and refuses a version lower than the live one unless it is given `--allow-version-downgrade` (see Release in `../CONTRIBUTING.md`).

Pass a flag as `bun run deploy --allow-any-tree`. `bun run downloads` prints the daily download counts and needs `CLOUDFLARE_READ_TOKEN` set to an API token that may read account analytics.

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
An example runs on the Mac that builds the site and can read any file there, and whatever it shows ends up in the published video. Review changes to `pages/` like code before building and deploying.

## Add a video

Image syntax with a video path under `media/`, relative to `docs/`. The file is copied into `../origami-site/public/docs/`; any other path fails the build.

    ![caption](media/clips/surf.mp4)

## Example footage

The examples use two free Pexels clips, 9 seconds each scaled to 640 by 360, and one photo cropped to 1280 by 720:

- `media/clips/waterfall.mp4`, from 0:04 of https://www.pexels.com/video/drone-footage-of-a-waterfall-8226944/
- `media/clips/surf.mp4`, from 0:03 of https://www.pexels.com/video/an-aerial-footage-of-surfers-on-the-sea-15271760/
- `media/valley.jpg`, https://www.pexels.com/photo/rocky-mountain-1867601/
