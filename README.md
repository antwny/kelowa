
<div align="center">

  <img src="docs/kelowa.svg" width="110" alt="Kelowa">

  # Kelowa Store

  **One store. Beyond distributions.**

  Discover, install and manage Linux apps in one place.

  A modern, open-source app store built with Rust and GPUI.

  [![Release](https://img.shields.io/github/v/release/antwny/kelowa?style=flat-square&color=8B5CF6)](https://github.com/antwny/kelowa/releases/latest)
  [![Downloads](https://img.shields.io/github/downloads/antwny/kelowa/total?style=flat-square&color=8B5CF6)](https://github.com/antwny/kelowa/releases)
  [![Stars](https://img.shields.io/github/stars/antwny/kelowa?style=flat-square&color=8B5CF6)](https://github.com/antwny/kelowa/stargazers)
  [![License](https://img.shields.io/github/license/antwny/kelowa?style=flat-square)](LICENSE)

  [Download](https://github.com/antwny/kelowa/releases/latest) · [Features](#features) · [Report an issue](https://github.com/antwny/kelowa/issues)

</div>

## Installation

```bash
curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh
```

You can also download the [Linux x86-64 tar.gz release](https://github.com/antwny/kelowa/releases/latest) and its SHA-256 checksum. These are Kelowa's two distribution methods.

<img src="web/public/media/screenshots/discover-feed.en.webp" alt="Discover feed in Kelowa in English" width="100%">

[Site em português do Brasil](https://antwny.github.io/kelowa/pt-br/) · As capturas de tela ainda mostram a interface em inglês.

Linux x86-64 · Wayland & X11 · Vulkan · No sudo required to install Kelowa itself · [Installation guide](docs/INSTALL.md) · [Guia em português](docs/INSTALL.pt-BR.md) · [View installer](install.sh)

---

## Discover without limits

Your favorite Linux apps, open-source projects and software
repositories, brought together in a single desktop experience.

No more switching between package managers, websites
and download pages.

## Features

- **Discover** — Explore popular apps, trending projects and recent releases.
- **Flatpak** — Discover, install and update apps from Flathub.
- **AppImage** — Discover and install apps with desktop integration.
- **[Experimental local conversion](docs/CONVERSION.md)** — Convert supported desktop DEB and RPM packages to AppImage without installing them.
- **[Automatic catalog translation](docs/TRANSLATION.md)** — Translate public app descriptions on demand into Spanish or Brazilian Portuguese using MyMemory, with local caching and original app names preserved.
- **PkgForge AnyLinux** — Browse its AppImage metadata alongside AppImage Vault; Kelowa resolves compatible GitHub release assets only when you install.
- **Local packages** — Open AppImage, Flatpak, DEB, RPM and Pacman files from your file manager or choose them in Downloads. Kelowa confirms the file and installs it with the appropriate backend.
- **GitHub Releases** — Find, download and install compatible release assets.
- **Native packages** — Support for APT, Pacman, DNF and Zypper.
- **AUR** — Explore community packages and inspect build files.
- **Updates** — Manage supported software updates in one place.
- **Native experience** — Built with Rust and GPUI.

## Make it yours

Customize Kelowa to match your desktop.

- Light, dark and system themes.
- Custom accent colors.
- Adjustable and collapsible sidebar.
- Interface density.
- Window opacity and background blur.

Window effects depend on compositor support.

## Compatibility

| Distribution family | Package manager |
| :--- | :--- |
| Arch Linux / CachyOS | Pacman |
| Ubuntu / Debian | APT |
| Fedora | DNF |
| openSUSE | Zypper |

Kelowa is in early development. Compatibility may vary
depending on your distribution and desktop environment.

## Update & Uninstall

Update directly from the application or run:

```bash
kelowa --update
```

To uninstall:

```bash
kelowa --uninstall
```

## Build from source

```bash
git clone https://github.com/antwny/kelowa.git
cd kelowa
cargo run --locked -p kelowa-app
```


## Contributing

Contributions, suggestions and bug reports are welcome.

[Contribute](docs/CONTRIBUTING.md) · [Report a bug](https://github.com/antwny/kelowa/issues) · [Security](docs/SECURITY.md) · [Architecture](docs/ARCHITECTURE.md)

## Community & Support

Kelowa is free and open-source software.

If you enjoy using Kelowa, consider starring the repository,
sharing it with others or supporting its development.

<div align="center">

  [![YouTube](https://img.shields.io/badge/YouTube-FF0000?style=for-the-badge&logo=youtube&logoColor=white)](https://www.youtube.com/@antwny)
  [![Reddit](https://img.shields.io/badge/Reddit-FF4500?style=for-the-badge&logo=reddit&logoColor=white)](https://www.reddit.com/user/antw-ny/)
  [![GitHub](https://img.shields.io/badge/GitHub-181717?style=for-the-badge&logo=github&logoColor=white)](https://github.com/antwny)
  [![PayPal](https://img.shields.io/badge/Donate-003087?style=for-the-badge&logo=paypal&logoColor=white)](https://www.paypal.com/donate/?business=antwnyab@gmail.com&no_recurring=0&currency_code=USD)

</div>

---

<div align="center">

  <img src="docs/kelowa.svg" width="48" alt="Kelowa">

  **Made for Linux. Built for freedom.**

  One store. Beyond distributions.

  [![Star on GitHub](https://img.shields.io/badge/Star%20on%20GitHub-181717?style=for-the-badge&logo=github&logoColor=white)](https://github.com/antwny/kelowa)


</div>
