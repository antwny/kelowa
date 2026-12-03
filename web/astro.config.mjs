import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://antwny.github.io',
  base: '/kelowa/',
  output: 'static',
  build: { format: 'file' },
  devToolbar: { enabled: false },
});
