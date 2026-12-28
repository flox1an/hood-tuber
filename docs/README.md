# HoodTuber Docs

This folder contains both **plain Markdown guides** (readable offline in any editor or on GitHub) and a **separately hostable static docs site** with no build step or npm dependencies.

## Open Offline

Open `docs/index.html` directly in your browser. All content is bundled into `docs/content.js` for offline viewing (no `fetch()` required, so it works over `file://`).

## Test Locally with a Server

```sh
python3 -m http.server 8080 --directory docs
```

Then open `http://127.0.0.1:8080` in your browser.

## Host Separately

You can publish the `docs/` folder directly on any static host:

- **GitHub Pages:** Set the publishing source to `/docs`.
- **Cloudflare Pages / Netlify:** Leave the build command empty and set the publish directory to `docs`.
- **Caddy / Nginx:** Serve `docs/` as the document root.

## Updating the Offline Bundle

After editing any file in `docs/setup/*.md`, regenerate `docs/content.js`:

```sh
python3 docs/build.py
```

## Files

- `index.html`, `styles.css`, `app.js`, `content.js` — Static docs site
- `setup/overview.md` — Overview & audio modes
- `setup/macos.md` — macOS offline setup guide
- `setup/windows.md` — Windows offline setup guide
- `setup/linux.md` — Linux offline setup guide
- `setup/models.md` — Included models & gallery
- `setup/create-with-ai.md` — Build custom models with AI (`hoodtuber guide`)
- `setup/roadmap.md` — Competitive comparison & roadmap
