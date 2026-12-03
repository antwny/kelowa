# Kelowa website — design direction

## Product truth

Kelowa is an early-development Linux desktop app store built with Rust and GPUI. The interface brings together real discovery and install paths across Flathub, AppImage, GitHub Releases and native package repositories. Pages must distinguish discovery from installation and must not imply that every source supports the same operations. The existing angular orange mark and bundled Inter family are the identity anchors.

## Direction: the open catalog

The site treats software discovery like a carefully edited catalog: a large, tangible desktop canvas leads; narrow editorial captions explain what that canvas represents; source names form a continuous index rather than a grid of sales cards. The orange mark’s three cuts become a small navigation motif and occasional alignment cue. Product media is the visual subject. Until real captures arrive, abstract placeholders are clearly labeled and maintain the exact media aspect ratio.

This direction keeps the asymmetry and strong product demonstration found in modern software sites, while avoiding their repeated centered hero, fake browser chrome, feature-card grids and generic glow effects. The references informed pacing, hierarchy, and image-to-copy balance only; the layout and graphic motif are specific to Kelowa.

## Tokens

| Token | Value | Use |
|---|---|---|
| Brand orange | `#FF4D24` | Actions, mark, one or two precise highlights |
| Ink | `#111111` | Light theme text and dark theme base |
| Paper | `#FFFFFF` | Light canvas |
| Chalk | `#F5F5F5` | Secondary light surface |
| Night surface | `#1C1C1C` | Dark panels |
| Quiet | `#888888` | Secondary copy and metadata |

Inter is served locally from the repository’s bundled font files so the site and desktop app share a voice. Use a compact, heavy display scale for headlines, regular sentence case for copy, and a local monospace stack only for commands and technical metadata. Do not load external font services.

## Layout concept

Desktop navigation stays in a compact, ruled top band. The hero title is left aligned on a narrow column; the install command sits beside its supporting requirements. A wide 16:9 media field spans beneath both, giving the product a deliberate stage. Sections alternate between full-width visual canvases and left copy/right media editorial splits. The sources row is a single indexed strip with varied marks, not eight cards. Customization uses an interactive theme switch over a shared media frame. On mobile, all two-column sections become one column and horizontal overflow is clipped at its source.

```text
┌ brand ───────────── features / download / github ─ language / theme ┐
│ One store.              install command                            │
│ Beyond distributions.   Linux requirements                         │
├─────────────────────────────────────────────────────────────────────┤
│                     PRODUCT MEDIA 16:9                              │
├─────────── source index: Flatpak · AppImage · GitHub · native ──────┤
│ copy       [wide media]                                             │
│ [wide media]       copy                                             │
│ customization / light-dark media switch                             │
│ compatibility · download · community                                │
└─────────────────────────────────────────────────────────────────────┘
```

## Motion and interaction

One restrained entrance reveals the hero media. Scroll reveals are small opacity changes only and are disabled for reduced-motion preferences. Buttons give short press/hover feedback. Theme and language persist locally. Media frames keep their aspect ratio through loading and show their abstract, accessible placeholder whenever the configured file is unavailable. Theme previews switch with a short crossfade.

## Self-review against the brief

- The product remains the largest visual element; copy stays short and factual.
- Orange is reserved for the original mark and active actions, not used as a page-wide wash.
- Light and dark modes share the same editorial structure but have separately tuned surfaces and rules.
- Release version is omitted unless a reliable build-time source is added; the stable GitHub Releases link always works.
- No third-party API is needed to render core content.
