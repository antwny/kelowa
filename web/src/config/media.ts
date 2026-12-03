export type MediaAsset = {
  id: string;
  title: string;
  titleEs?: string;
  src?: string;
  webm?: string;
  kind: 'image' | 'video';
  ratio: string;
  recommended: string;
  filename: string;
  alt: string;
  fit?: 'cover' | 'contain';
  poster?: string;
};

const spanishTitles: Record<string, string> = {
  hero: 'Kelowa — Descubrir',
  discover: 'Descubrir',
  details: 'Detalles de la aplicación',
  releases: 'GitHub Releases',
  appimage: 'AppImage',
  updates: 'Actualizaciones',
  dark: 'Tema oscuro',
  light: 'Tema claro',
  appearance: 'Ajustes de apariencia',
};

const image = (id: string, title: string, filename: string): MediaAsset => ({
  id,
  title,
  titleEs: spanishTitles[id],
  src: `/media/screenshots/${filename}`,
  kind: 'image',
  ratio: '16:9',
  recommended: '1920 × 1080',
  filename,
  alt: `${title} — Kelowa desktop app screenshot`,
  fit: 'cover',
});

export const media = {
  hero: image('hero', 'Kelowa — Discover', 'hero-discover.webp'),
  discover: image('discover', 'Discover', 'discover.webp'),
  details: image('details', 'Application details', 'app-details.webp'),
  releases: image('releases', 'GitHub Releases', 'github-releases.webp'),
  appimage: image('appimage', 'AppImage', 'appimage.webp'),
  updates: image('updates', 'Updates', 'updates.webp'),
  dark: image('dark', 'Dark theme', 'theme-dark.webp'),
  light: image('light', 'Light theme', 'theme-light.webp'),
  appearance: image('appearance', 'Appearance settings', 'appearance.webp'),
  showcase: {
    id: 'showcase',
    title: 'Kelowa — product film',
    titleEs: 'Kelowa — vídeo de presentación',
    src: '/media/videos/showcase.mp4',
    webm: '/media/videos/showcase.webm',
    kind: 'video',
    ratio: '16:9',
    recommended: '1920 × 1080',
    filename: 'showcase.mp4',
    poster: '/media/posters/showcase-poster.webp',
    alt: 'Kelowa product showcase video',
  } satisfies MediaAsset,
} satisfies Record<string, MediaAsset>;
