export type MediaAsset = {
  id: string;
  src: string;
  srcEs?: string;
  width: number;
  height: number;
  alt: string;
};
const shot = (
  id: string,
  file: string,
  alt: string,
  width = 1366,
  height = 736,
  es?: string,
): MediaAsset => ({
  id,
  src: `/media/screenshots/${file}`,
  srcEs: es ? `/media/screenshots/${es}` : undefined,
  width,
  height,
  alt,
});
export const media = {
  hero: shot(
    "hero",
    "discover-hero.en.png",
    "Kelowa Discover with featured applications",
    1366,
    736,
    "discover-hero.es.webp",
  ),
  feed: shot(
    "feed",
    "discover-feed.en.webp",
    "Featured apps and discovery feed",
    1350,
    716,
  ),
  categories: shot(
    "categories",
    "app-categories.es.webp",
    "Application categories in Kelowa",
  ),
  details: shot(
    "details",
    "application-details.en.webp",
    "Application details and install options",
    1366,
    736,
    "application-details.es.webp",
  ),
  releaseSearch: shot(
    "release-search",
    "github-release-search.es.webp",
    "GitHub project search in Kelowa",
  ),
  releaseDetails: shot(
    "release-details",
    "github-release-details.es.webp",
    "GitHub release details and assets",
  ),
  installation: shot(
    "installation",
    "application-installation.es.webp",
    "Installation progress and operation queue",
  ),
  installation2: shot(
    "installation",
    "discovery-to-installation.webp",
    "Installation progress and operation queue",
  ),
  updates: shot(
    "updates",
    "software-updates.en.webp",
    "Available software updates",
  ),
  sources: shot(
    "sources",
    "package-sources.es.webp",
    "Configured software sources",
  ),
  dark: shot("dark", "dark-theme.es.webp", "Kelowa dark theme"),
  light: shot("light", "light-theme.es.webp", "Kelowa light theme"),
  appearance: shot(
    "appearance",
    "appearance-settings.es.webp",
    "Appearance settings in Kelowa",
  ),
} as const;
