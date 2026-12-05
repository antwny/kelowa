export type MediaAsset = {
  id: string;
  src?: string;
  srcEn?: string;
  kind: 'image' | 'video';
  alt: string;
  poster?: string;
  webm?: string;
};

const image = (id: string, file: string, alt: string, fileEn?: string): MediaAsset => ({
  id,
  src: `/media/screenshots/${file}`,
  srcEn: fileEn ? `/media/screenshots/${fileEn}` : undefined,
  kind: 'image',
  alt,
});

export const media = {
  hero: image('hero', 'discover-hero.es.webp', 'Kelowa discovery screen', 'discover-hero.en.webp'),
  discover: image('discover', 'app-categories.es.webp', 'Kelowa app categories'),
  details: image('details', 'application-details.es.webp', 'Kelowa application details', 'application-details.en.webp'),
  releases: image('releases', 'github-release-search.es.webp', 'Kelowa GitHub Releases search'),
  appimage: image('appimage', 'application-installation.es.webp', 'Kelowa application installation progress'),
  updates: image('updates', 'package-sources.es.webp', 'Kelowa software sources', 'software-updates.en.webp'),
  dark: image('dark', 'dark-theme.es.webp', 'Kelowa in dark theme'),
  light: image('light', 'light-theme.es.webp', 'Kelowa in light theme'),
  appearance: image('appearance', 'appearance-settings.es.webp', 'Kelowa appearance settings'),
  showcase: {
    id: 'showcase',
    webm: '/media/videos/kelowa-showcase.webm',
    kind: 'video',
    poster: '/media/posters/showcase-poster.webp',
    alt: 'Kelowa product showcase video',
  } satisfies MediaAsset,
} satisfies Record<string, MediaAsset>;
