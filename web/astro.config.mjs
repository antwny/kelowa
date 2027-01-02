import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://antwny.github.io',
  base: '/kelowa/',
  output: 'static',
  build: { format: 'directory' },
  integrations: [
    starlight({
      title: {
        en: 'Kelowa',
        es: 'Kelowa',
        'pt-BR': 'Kelowa',
      },
      description: 'Guides and reference for the Kelowa Linux application store.',
      defaultLocale: 'root',
      locales: {
        root: { label: 'English', lang: 'en' },
        es: { label: 'Español', lang: 'es' },
        'pt-br': { label: 'Português (Brasil)', lang: 'pt-BR' },
      },
      logo: { src: './src/assets/kelowa.svg', alt: 'Kelowa' },
      favicon: '/kelowa.svg',
      social: [
        { icon: 'github', label: 'GitHub', href: 'https://github.com/antwny/kelowa' },
      ],
      sidebar: [
        {
          label: 'Start here',
          translations: { es: 'Empieza aquí', 'pt-BR': 'Comece aqui' },
          items: ['docs/getting-started', 'docs/installing', 'docs/sources'],
        },
        {
          label: 'Find and manage apps',
          translations: { es: 'Buscar y gestionar aplicaciones', 'pt-BR': 'Buscar e gerenciar aplicativos' },
          items: ['docs/workflows', 'docs/updates', 'docs/immutable-desktops', 'docs/converting-packages'],
        },
        {
          label: 'Settings and security',
          translations: { es: 'Ajustes y seguridad', 'pt-BR': 'Configurações e segurança' },
          items: ['docs/settings', 'docs/security'],
        },
        {
          label: 'Reference and help',
          translations: { es: 'Referencia y ayuda', 'pt-BR': 'Referência e ajuda' },
          items: ['docs/architecture', 'docs/troubleshooting', 'docs/contributing'],
        },
      ],
      customCss: ['./src/styles/starlight.css'],
      editLink: { baseUrl: 'https://github.com/antwny/kelowa/edit/main/web/src/content/docs/' },
      lastUpdated: true,
      tableOfContents: { minHeadingLevel: 2, maxHeadingLevel: 3 },
    }),
  ],
  devToolbar: { enabled: false },
});
