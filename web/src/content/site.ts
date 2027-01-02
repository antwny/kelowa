export type Language = "en";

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
    documentation: string;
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

export const siteContent: SiteContent = {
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
      documentation: "Docs",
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
  };
