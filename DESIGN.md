# Kelowa website — design direction

## Product truth

Kelowa is an early-development Linux desktop app store built with Rust and GPUI. The interface brings together real discovery and install paths across Flathub, AppImage, GitHub Releases and native package repositories. Pages must distinguish discovery from installation and must not imply that every source supports the same operations. The existing angular orange mark and bundled Inter family are the identity anchors.

## Direction: the open catalog

The site treats software discovery like a carefully edited catalog: a large, tangible desktop canvas leads; narrow editorial captions explain what that canvas represents; source names form a continuous index rather than a grid of sales cards. The orange mark’s three cuts become a small navigation motif and occasional alignment cue. Product media is the visual subject. Until real captures arrive, abstract placeholders are clearly labeled and maintain the exact media aspect ratio.

The current website uses Aura's editorial rhythm and material system: a 1280 px content width, Inter, a 72 px sticky translucent navigation, neutral light and charcoal surfaces, restrained motion and large real product media. Kelowa keeps its orange mark and its own discovery-led composition. The hero pairs the message with a real Discover capture; the video is an immersive dark section. Software sources appear as an index, while features alternate between wide media and short explanatory copy.

## Tokens

| Token | Value | Use |
|---|---|---|
| Brand orange | `#FF4D24` | Actions, mark, one or two precise highlights |
| Ink | `#1D1D1F` | Primary text and buttons |
| Paper | `#F5F5F7` | Light canvas and translucent navigation |
| Chalk | `#FFFFFF` | Secondary light surface |
| Night surface | `#1C1C1C` | Dark panels |
| Quiet | `#888888` | Secondary copy and metadata |

Inter is served locally from the repository’s bundled font files so the site and desktop app share a voice. Use a compact, heavy display scale for headlines, regular sentence case for copy, and a local monospace stack only for commands and technical metadata. Do not load external font services.

## Layout concept

Desktop navigation stays in a compact, ruled top band. The hero title is left aligned and Discover is visible beside it in the first viewport. Sections alternate between wide visual canvases and editorial splits. The sources row is an indexed strip, not a card grid. Customization and GitHub Releases use segmented controls over equal-ratio media. On mobile, two-column sections stack. Each screenshot keeps its intrinsic aspect ratio and uses one CSS radius and shadow; the originals remain untouched.

```text
┌ brand ── discover / features / compatibility / download ──────────┐
│                               GitHub / YouTube / Get Kelowa        │
│ One store.              real Discover screenshot                    │
│ Beyond distributions.                                               │
├─────────────────────────────────────────────────────────────────────┤
│                 PRODUCT VIDEO ON DARK STAGE                         │
├─────────── source index: Flatpak · AppImage · GitHub · native ──────┤
│ copy       [wide media]                                             │
│ [wide media]       copy                                             │
│ customization / light-dark media switch                             │
│ compatibility · download · community                                │
└─────────────────────────────────────────────────────────────────────┘
```

## Motion and interaction

The website is English-only and uses Aura's light palette. Navigation links use Aura's underline motion and the mobile menu follows its circular toggle. The light/dark control in the customization section previews Kelowa screenshots only. Screenshot previews crossfade in a shared grid cell without changing their dimensions. Native video controls remain functional and the video pauses when it leaves the viewport. Reduced-motion preferences disable transitions. All media paths are resolved with Astro's base URL.

## Local development

From `web/`, run `npm install`, then `npm run dev`. Astro serves the site under `/kelowa/`. Validate with `npm run build`, `npm run preview` and `npm run check:links`. GitHub Pages publishes the static `web/dist` output through the existing workflow. The published screenshot and video assets are stored in `web/public/media/`; `src/config/media.ts` records their intrinsic dimensions and localized variants.

## Self-review against the brief

- The product remains the largest visual element; copy stays short and factual.
- Orange is reserved for the original mark and active actions, not used as a page-wide wash.
- The light website theme follows Aura's palette; dark screenshots show Kelowa's application theme.
- Release version is omitted unless a reliable build-time source is added; the stable GitHub Releases link always works.
- No third-party API is needed to render core content.
