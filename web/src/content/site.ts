export type Language = "en" | "pt-BR";

type SourceItem = {
  symbol: string;
  title: string;
  detail: string;
};

type FaqItem = {
  question: string;
  answer: string;
};

type CommandItem = {
  command: string;
  detail: string;
};

type MediaAlt = {
  hero: string;
  feed: string;
  categories: string;
  details: string;
  releaseSearch: string;
  releaseDetails: string;
  installation: string;
  installation2: string;
  updates: string;
  sources: string;
  dark: string;
  light: string;
  appearance: string;
};

export type SiteContent = {
  lang: Language;
  locale: string;
  path: string;
  alternateLocale: string;
  alternate: {
    lang: Language;
    path: string;
    label: string;
    aria: string;
  };
  title: string;
  description: string;
  skipLink: string;
  nav: {
    homeAria: string;
    open: string;
    close: string;
    mainAria: string;
    discover: string;
    features: string;
    compatibility: string;
    download: string;
    install: string;
  };
  hero: {
    line1: string;
    line2: string;
    lead: string;
    install: string;
    github: string;
    facts: string;
  };
  sources: {
    title: string;
    intro: string;
    items: SourceItem[];
    footnote: string;
  };
  discover: {
    title: string;
    intro: string;
    body: string;
  };
  details: {
    title: string;
    body: string;
  };
  releases: {
    title: string;
    intro: string;
    searchLabel: string;
    detailsLabel: string;
    footnote: string;
  };
  local: {
    title: string;
    body: string;
    finePrint: string;
  };
  installation: {
    title: string;
    body: string;
    footnote: string;
  };
  updates: {
    title: string;
    body: string;
    finePrint: string;
  };
  customization: {
    title: string;
    intro: string;
    lightLabel: string;
    darkLabel: string;
    detail: string;
  };
  compatibility: {
    title: string;
    intro: string;
    footnote: string;
  };
  download: {
    title: string;
    body: string;
    guide: string;
    installerSource: string;
    terminalLabel: string;
    copyAria: string;
    finePrint: string;
    manual: string;
  };
  commands: {
    title: string;
    intro: string;
    items: CommandItem[];
  };
  faq: {
    title: string;
    intro: string;
    items: FaqItem[];
  };
  footer: {
    line1: string;
    line2: string;
    install: string;
    project: string;
    community: string;
    more: string;
    releases: string;
    documentation: string;
    report: string;
    contribute: string;
    aura: string;
    copyright: string;
    tagline: string;
  };
  copy: {
    label: string;
    copiedLabel: string;
    copiedStatus: string;
    error: string;
  };
  media: MediaAlt;
};

export const siteContent: Record<Language, SiteContent> = {
  en: {
    lang: "en",
    locale: "en_US",
    path: "",
    alternateLocale: "pt_BR",
    alternate: {
      lang: "pt-BR",
      path: "pt-br/",
      label: "Português",
      aria: "View this page in Portuguese",
    },
    title: "Kelowa Store — One Store. Beyond Distributions.",
    description:
      "Discover, install and manage Linux applications from Flathub, GitHub Releases, AppImage and native repositories with Kelowa, an open-source app store built with Rust and GPUI.",
    skipLink: "Skip to content",
    nav: {
      homeAria: "Kelowa home",
      open: "Open navigation",
      close: "Close navigation",
      mainAria: "Main navigation",
      discover: "Discover",
      features: "Features",
      compatibility: "Compatibility",
      download: "Download",
      install: "Install Kelowa",
    },
    hero: {
      line1: "One store.",
      line2: "Beyond distributions.",
      lead: "Discover, install and manage Linux apps from Flathub, GitHub Releases, AppImage and native repositories. All in one native desktop experience.",
      install: "Install Kelowa",
      github: "View on GitHub ↗",
      facts: "Free & open source · Built with Rust and GPUI.",
    },
    sources: {
      title: "One store. All your sources.",
      intro:
        "Kelowa brings compatible software sources together while each backend keeps its own capabilities.",
      items: [
        {
          symbol: "F",
          title: "Flatpak / Flathub",
          detail: "Discover · install · update",
        },
        {
          symbol: "A",
          title: "AppImage",
          detail: "Discover · desktop integration",
        },
        {
          symbol: "↗",
          title: "GitHub Releases",
          detail: "Projects · compatible assets",
        },
        {
          symbol: "$",
          title: "APT · Pacman · DNF · Zypper",
          detail: "Native package backends",
        },
        {
          symbol: "◎",
          title: "AUR",
          detail: "Browse and inspect only",
        },
      ],
      footnote:
        "Kelowa is a unified interface over compatible backends. It does not replace your system package manager.",
    },
    discover: {
      title: "Discover something new.",
      intro:
        "Featured apps, popular picks, weekly GitHub trends and recent releases make the catalog feel alive.",
      body: "Kelowa builds editorial views from real app icons and adapts their colors to the content. Browse across categories and open-source projects.",
    },
    details: {
      title: "Know what you’re installing.",
      body: "Read the description, inspect screenshots and check the source before choosing an available install action.",
    },
    releases: {
      title: "Beyond the usual repositories.",
      intro:
        "Discover GitHub projects, inspect their releases and choose compatible assets for your system.",
      searchLabel: "Search",
      detailsLabel: "Release details",
      footnote:
        "Installation depends on the asset format and the backend available on your distribution.",
    },
    local: {
      title: "Your downloads, ready to install.",
      body: "Discover AppImages, integrate them with your desktop or open a local package from your file manager. Kelowa confirms AppImage, Flatpak, DEB, RPM or Pacman files and selects a compatible backend.",
      finePrint:
        "Available formats depend on your distribution and installed backends.",
    },
    installation: {
      title: "From discovery to installation.",
      body: "Follow progress, review the queue and history, confirm cancellation where needed, retry compatible actions and inspect errors.",
      footnote:
        "“Close when done” waits for the queue to finish and keeps Kelowa open if an operation fails.",
    },
    updates: {
      title: "All your software, up to date.",
      body: "Review compatible app and system updates across supported backends. Kelowa can also update its own user-owned native installation.",
      finePrint:
        "Package-manager installations of Kelowa must be updated through that package manager.",
    },
    customization: {
      title: "Your desktop. Your style.",
      intro:
        "Choose light, dark or system theme; set an accent, sidebar size and interface density.",
      lightLabel: "Light",
      darkLabel: "Dark",
      detail:
        "Window opacity and background blur are available when your compositor supports them.",
    },
    compatibility: {
      title: "One store. Many distributions.",
      intro:
        "Linux x86-64 on Wayland or X11, with a working Vulkan graphics stack.",
      footnote:
        "AUR is available for exploration and build-file inspection only. Kelowa is in early development; support varies by distribution, desktop and backend. The native binary needs glibc, libxcb, libxkbcommon and libxkbcommon-x11.",
    },
    download: {
      title: "Start with one command.",
      body: "The official installer checks the release archive and installs Kelowa in your home directory. Installing Kelowa itself needs no sudo.",
      guide: "Installation guide ↗",
      installerSource: "Installer source ↗",
      terminalLabel: "Terminal",
      copyAria: "Copy installation command",
      finePrint:
        "Linux x86-64 · Wayland or X11 · Vulkan · required system libraries. Installing other software through system package managers may require administrator authorization.",
      manual: "Manual download: latest stable tar.gz and SHA-256 ↗",
    },
    commands: {
      title: "Common Kelowa commands.",
      intro: "Manage your user-owned native installation from a terminal.",
      items: [
        {
          command: "kelowa --version",
          detail: "Show the installed version.",
        },
        {
          command: "kelowa --update",
          detail: "Check and install the latest stable native release.",
        },
        {
          command: "kelowa --uninstall",
          detail: "Remove the user installation; keep settings and downloads.",
        },
      ],
    },
    faq: {
      title: "Common questions.",
      intro:
        "A few practical answers about sources, installation and compatibility.",
      items: [
        {
          question: "What is Kelowa?",
          answer:
            "A native Linux desktop app store built with Rust and GPUI for discovering, installing and managing software from supported sources.",
        },
        {
          question: "Which Linux distributions are supported?",
          answer:
            "Kelowa has backends for Arch/CachyOS, Ubuntu/Debian, Fedora and openSUSE. Support varies with your system and is still in early development.",
        },
        {
          question: "Does Kelowa replace my package manager?",
          answer:
            "No. It provides a unified interface over compatible package backends.",
        },
        {
          question: "Can Kelowa install apps from GitHub Releases?",
          answer:
            "It can discover releases and install compatible assets when their format and your backend allow it. Not every release asset is installable.",
        },
        {
          question: "Does Kelowa support AppImage?",
          answer:
            "Yes. Kelowa can discover and install AppImages with desktop integration. Kelowa itself is currently released as a tar.gz archive.",
        },
        {
          question: "Can I install local packages?",
          answer:
            "You can open AppImage, Flatpak, DEB, RPM and Pacman files. Installation depends on your distribution and available backend.",
        },
        {
          question: "Does Kelowa support AUR installation?",
          answer:
            "Not in the current stable release. AUR is available for discovery and build-file inspection.",
        },
        {
          question: "Does Kelowa require sudo?",
          answer:
            "Installing Kelowa in your home directory does not. Installing software through system package managers may require administrator authorization.",
        },
        {
          question: "How do I update Kelowa?",
          answer:
            "Use the app's native update path or kelowa --update for a user-owned native installation. Package-manager installs must use their package manager.",
        },
        {
          question: "Why are blur and opacity unavailable on my desktop?",
          answer:
            "Those window effects depend on compositor support. Kelowa disables options when support cannot be detected reliably.",
        },
        {
          question: "Is Kelowa free and open source?",
          answer:
            "Yes. The source is public on GitHub under GPL-3.0-or-later.",
        },
      ],
    },
    footer: {
      line1: "Made for Linux.",
      line2: "Built for freedom.",
      install: "Install Kelowa",
      project: "Project",
      community: "Community",
      more: "More",
      releases: "Releases",
      documentation: "Documentation",
      report: "Report an issue",
      contribute: "Contribute",
      aura: "Aura, another project",
      copyright: "© 2027 Kelowa",
      tagline: "An open catalog for the Linux desktop.",
    },
    copy: {
      label: "Copy",
      copiedLabel: "Copied",
      copiedStatus: "Copied to clipboard.",
      error: "Could not copy. Select the command manually.",
    },
    media: {
      hero: "Kelowa Discover with featured applications",
      feed: "Featured apps and discovery feed",
      categories: "Application categories in Kelowa",
      details: "Application details and install options",
      releaseSearch: "GitHub project search in Kelowa",
      releaseDetails: "GitHub release details and assets",
      installation: "Installation progress and operation queue",
      installation2: "Installation progress and operation queue",
      updates: "Available software updates",
      sources: "Configured software sources",
      dark: "Kelowa dark theme",
      light: "Kelowa light theme",
      appearance: "Appearance settings in Kelowa",
    },
  },
  "pt-BR": {
    lang: "pt-BR",
    locale: "pt_BR",
    path: "pt-br/",
    alternateLocale: "en_US",
    alternate: {
      lang: "en",
      path: "",
      label: "English",
      aria: "Ver esta página em inglês",
    },
    title: "Kelowa Store — Uma loja. Além das distribuições.",
    description:
      "Descubra, instale e gerencie aplicativos Linux do Flathub, GitHub Releases, AppImage e repositórios nativos com o Kelowa, uma loja de aplicativos de código aberto feita com Rust e GPUI.",
    skipLink: "Pular para o conteúdo",
    nav: {
      homeAria: "Página inicial do Kelowa",
      open: "Abrir navegação",
      close: "Fechar navegação",
      mainAria: "Navegação principal",
      discover: "Descobrir",
      features: "Recursos",
      compatibility: "Compatibilidade",
      download: "Baixar",
      install: "Instalar o Kelowa",
    },
    hero: {
      line1: "Uma loja.",
      line2: "Além das distribuições.",
      lead: "Descubra, instale e gerencie aplicativos Linux do Flathub, GitHub Releases, AppImage e repositórios nativos. Tudo em uma única experiência nativa para desktop.",
      install: "Instalar o Kelowa",
      github: "Ver no GitHub ↗",
      facts: "Gratuito e de código aberto · Feito com Rust e GPUI.",
    },
    sources: {
      title: "Uma loja. Todas as suas fontes.",
      intro:
        "O Kelowa reúne fontes de software compatíveis, enquanto cada backend mantém suas próprias funcionalidades.",
      items: [
        {
          symbol: "F",
          title: "Flatpak / Flathub",
          detail: "Descobrir · instalar · atualizar",
        },
        {
          symbol: "A",
          title: "AppImage",
          detail: "Descobrir · integração com o desktop",
        },
        {
          symbol: "↗",
          title: "GitHub Releases",
          detail: "Projetos · arquivos compatíveis",
        },
        {
          symbol: "$",
          title: "APT · Pacman · DNF · Zypper",
          detail: "Backends de pacotes nativos",
        },
        {
          symbol: "◎",
          title: "AUR",
          detail: "Apenas navegar e inspecionar",
        },
      ],
      footnote:
        "O Kelowa é uma interface unificada sobre backends compatíveis. Ele não substitui o gerenciador de pacotes do seu sistema.",
    },
    discover: {
      title: "Descubra algo novo.",
      intro:
        "Aplicativos em destaque, escolhas populares, tendências semanais do GitHub e lançamentos recentes dão vida ao catálogo.",
      body: "O Kelowa monta vitrines editoriais com ícones reais dos aplicativos e adapta as cores ao conteúdo. Navegue por categorias e projetos de código aberto.",
    },
    details: {
      title: "Saiba o que você está instalando.",
      body: "Leia a descrição, veja as capturas de tela e confira a fonte antes de escolher uma ação de instalação disponível.",
    },
    releases: {
      title: "Além dos repositórios de sempre.",
      intro:
        "Descubra projetos no GitHub, inspecione suas versões e escolha arquivos compatíveis com o seu sistema.",
      searchLabel: "Busca",
      detailsLabel: "Detalhes da versão",
      footnote:
        "A instalação depende do formato do arquivo e do backend disponível na sua distribuição.",
    },
    local: {
      title: "Seus downloads, prontos para instalar.",
      body: "Descubra AppImages, integre-os ao desktop ou abra um pacote local pelo gerenciador de arquivos. O Kelowa confirma arquivos AppImage, Flatpak, DEB, RPM ou Pacman e seleciona um backend compatível.",
      finePrint:
        "Os formatos disponíveis dependem da sua distribuição e dos backends instalados.",
    },
    installation: {
      title: "Da descoberta à instalação.",
      body: "Acompanhe o progresso, revise a fila e o histórico, confirme cancelamentos quando necessário, tente novamente ações compatíveis e inspecione erros.",
      footnote:
        "“Fechar ao terminar” aguarda a fila terminar e mantém o Kelowa aberto se uma operação falhar.",
    },
    updates: {
      title: "Todos os seus programas em dia.",
      body: "Revise atualizações compatíveis de aplicativos e do sistema nos backends suportados. O Kelowa também pode atualizar sua própria instalação nativa do usuário.",
      finePrint:
        "Instalações do Kelowa feitas por gerenciadores de pacotes devem ser atualizadas por esse mesmo gerenciador.",
    },
    customization: {
      title: "Seu desktop. Seu estilo.",
      intro:
        "Escolha o tema claro, escuro ou do sistema; defina a cor de destaque, o tamanho da barra lateral e a densidade da interface.",
      lightLabel: "Claro",
      darkLabel: "Escuro",
      detail:
        "A opacidade da janela e o desfoque do fundo ficam disponíveis quando o seu compositor oferece suporte.",
    },
    compatibility: {
      title: "Uma loja. Muitas distribuições.",
      intro:
        "Linux x86-64 em Wayland ou X11, com uma pilha gráfica Vulkan funcional.",
      footnote:
        "O AUR está disponível apenas para exploração e inspeção de arquivos de compilação. O Kelowa está em desenvolvimento inicial; o suporte varia conforme a distribuição, o desktop e o backend. O binário nativo requer glibc, libxcb, libxkbcommon e libxkbcommon-x11.",
    },
    download: {
      title: "Comece com um comando.",
      body: "O instalador oficial verifica o arquivo da versão e instala o Kelowa no seu diretório pessoal. A instalação do Kelowa em si não precisa de sudo.",
      guide: "Guia de instalação ↗",
      installerSource: "Código do instalador ↗",
      terminalLabel: "Terminal",
      copyAria: "Copiar comando de instalação",
      finePrint:
        "Linux x86-64 · Wayland ou X11 · Vulkan · bibliotecas de sistema necessárias. Instalar outros programas pelos gerenciadores de pacotes do sistema pode exigir autorização de administrador.",
      manual: "Download manual: tar.gz estável mais recente e SHA-256 ↗",
    },
    commands: {
      title: "Comandos comuns do Kelowa.",
      intro: "Gerencie sua instalação nativa do usuário pelo terminal.",
      items: [
        {
          command: "kelowa --version",
          detail: "Mostra a versão instalada.",
        },
        {
          command: "kelowa --update",
          detail: "Verifica e instala a versão nativa estável mais recente.",
        },
        {
          command: "kelowa --uninstall",
          detail:
            "Remove a instalação do usuário; mantém configurações e downloads.",
        },
      ],
    },
    faq: {
      title: "Perguntas frequentes.",
      intro:
        "Algumas respostas práticas sobre fontes, instalação e compatibilidade.",
      items: [
        {
          question: "O que é o Kelowa?",
          answer:
            "Uma loja de aplicativos nativa para desktop Linux, feita com Rust e GPUI para descobrir, instalar e gerenciar programas de fontes compatíveis.",
        },
        {
          question: "Quais distribuições Linux são suportadas?",
          answer:
            "O Kelowa tem backends para Arch/CachyOS, Ubuntu/Debian, Fedora e openSUSE. O suporte varia conforme o seu sistema e ainda está em desenvolvimento inicial.",
        },
        {
          question: "O Kelowa substitui o meu gerenciador de pacotes?",
          answer:
            "Não. Ele oferece uma interface unificada sobre backends de pacotes compatíveis.",
        },
        {
          question: "O Kelowa pode instalar aplicativos do GitHub Releases?",
          answer:
            "Ele pode descobrir versões e instalar arquivos compatíveis quando o formato e o seu backend permitem. Nem todo arquivo de versão é instalável.",
        },
        {
          question: "O Kelowa suporta AppImage?",
          answer:
            "Sim. O Kelowa pode descobrir e instalar AppImages com integração ao desktop. O próprio Kelowa atualmente é distribuído como um arquivo tar.gz.",
        },
        {
          question: "Posso instalar pacotes locais?",
          answer:
            "Você pode abrir arquivos AppImage, Flatpak, DEB, RPM e Pacman. A instalação depende da sua distribuição e do backend disponível.",
        },
        {
          question: "O Kelowa suporta instalação pelo AUR?",
          answer:
            "Não na versão estável atual. O AUR está disponível para descoberta e inspeção de arquivos de compilação.",
        },
        {
          question: "O Kelowa precisa de sudo?",
          answer:
            "Instalar o Kelowa no seu diretório pessoal não precisa. Instalar programas pelos gerenciadores de pacotes do sistema pode exigir autorização de administrador.",
        },
        {
          question: "Como atualizo o Kelowa?",
          answer:
            "Use o caminho de atualização nativo do aplicativo ou kelowa --update para uma instalação nativa do usuário. Instalações feitas por gerenciadores de pacotes devem usar esse gerenciador.",
        },
        {
          question: "Por que desfoque e opacidade não estão disponíveis no meu desktop?",
          answer:
            "Esses efeitos de janela dependem do suporte do compositor. O Kelowa desativa as opções quando o suporte não pode ser detectado com segurança.",
        },
        {
          question: "O Kelowa é gratuito e de código aberto?",
          answer:
            "Sim. O código-fonte é público no GitHub sob a licença GPL-3.0-or-later.",
        },
      ],
    },
    footer: {
      line1: "Feito para Linux.",
      line2: "Construído para a liberdade.",
      install: "Instalar o Kelowa",
      project: "Projeto",
      community: "Comunidade",
      more: "Mais",
      releases: "Versões",
      documentation: "Documentação",
      report: "Relatar um problema",
      contribute: "Contribuir",
      aura: "Aura, outro projeto",
      copyright: "© 2027 Kelowa",
      tagline: "Um catálogo aberto para o desktop Linux.",
    },
    copy: {
      label: "Copiar",
      copiedLabel: "Copiado",
      copiedStatus: "Copiado para a área de transferência.",
      error: "Não foi possível copiar. Selecione o comando manualmente.",
    },
    media: {
      hero: "Tela Descobrir do Kelowa com aplicativos em destaque",
      feed: "Aplicativos em destaque e feed de descoberta",
      categories: "Categorias de aplicativos no Kelowa",
      details: "Detalhes do aplicativo e opções de instalação",
      releaseSearch: "Busca de projetos do GitHub no Kelowa",
      releaseDetails: "Detalhes e arquivos de uma versão do GitHub",
      installation: "Progresso da instalação e fila de operações",
      installation2: "Progresso da instalação e fila de operações",
      updates: "Atualizações de software disponíveis",
      sources: "Fontes de software configuradas",
      dark: "Tema escuro do Kelowa",
      light: "Tema claro do Kelowa",
      appearance: "Configurações de aparência no Kelowa",
    },
  },
};
