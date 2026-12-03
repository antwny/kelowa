# Kelowa website media guide

The website builds and deploys without final screenshots or video. Each frame keeps its aspect ratio while a branded abstract placeholder is shown. The placeholder identifies the resource, media type, recommended dimensions, aspect ratio and destination filename. It hides when a valid image loads or video data becomes available; missing or invalid files return to the placeholder.

## Resources to prepare

Use lossless source captures where practical, then export screenshots as WebP (AVIF is also fine after updating the file path in `web/src/config/media.ts`). Use H.264 MP4 and/or WebM for video. Keep interface text readable at the displayed size and avoid baking in browser chrome. The recommended desktop source is 1920 × 1080, 16:9.

| Resource | Recommended size | Destination | Used in |
|---|---:|---|---|
| Hero / Discover | 1920 × 1080 · 16:9 | `web/public/media/screenshots/hero-discover.webp` | Main hero stage |
| Discover | 1920 × 1080 · 16:9 | `web/public/media/screenshots/discover.webp` | Discover feature |
| Application details | 1920 × 1080 · 16:9 | `web/public/media/screenshots/app-details.webp` | Browse and install feature |
| GitHub Releases | 1920 × 1080 · 16:9 | `web/public/media/screenshots/github-releases.webp` | GitHub Releases feature |
| AppImage | 1920 × 1080 · 16:9 | `web/public/media/screenshots/appimage.webp` | Overlaid beside Releases |
| Updates | 1920 × 1080 · 16:9 | `web/public/media/screenshots/updates.webp` | Updates feature |
| Dark theme | 1920 × 1080 · 16:9 | `web/public/media/screenshots/theme-dark.webp` | Interactive theme comparison |
| Light theme | 1920 × 1080 · 16:9 | `web/public/media/screenshots/theme-light.webp` | Interactive theme comparison |
| Appearance settings | 1920 × 1080 · 16:9 | `web/public/media/screenshots/appearance.webp` | Overlaid beside theme comparison |
| Product video poster | 1920 × 1080 · 16:9 | `web/public/media/posters/showcase-poster.webp` | Video loading/poster frame |
| Product video | 1920 × 1080 · 16:9 | `web/public/media/videos/showcase.mp4` and/or `showcase.webm` | Product film section |

Optional placeholder artwork can live in `web/public/media/placeholders/`. The live placeholders are CSS compositions and do not depend on those files.

## Replace a placeholder

Place a resource at its listed path with the exact filename. No component or stylesheet changes are needed. The website automatically swaps the placeholder for a valid image or playable video and preserves the same dimensions. If you prefer another name or format, change that entry in `web/src/config/media.ts`.

To use a video in another frame, set its `kind` to `video`, point `src` at an MP4 and optionally set `webm`, `poster`, `autoplay`, `loop` and `controls` on the `MediaFrame` use. To make the hero a video, change the `hero` media entry and its `kind`; the surrounding stage does not need layout changes. Autoplay is off by default; autoplaying videos are muted by the component.

`MediaFrame.astro` also accepts `maxWidth`, `ratio`, `recommended`, `alt`, `fit`, `eager` and `showPlaceholder`. Set `showPlaceholder={false}` to keep the reserved media area but hide the abstract guide. Missing media remains a quiet empty surface in that mode.

## Local preview

From `web/`, run `npm install` once and `npm run dev`. Add real media to the public folders while the dev server is running; refresh to see it. Before a release, run `npm run build` and inspect `web/dist/index.html` (the site is configured for the `/kelowa/` GitHub Pages base path).
