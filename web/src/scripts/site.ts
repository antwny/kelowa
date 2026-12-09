const es: Record<string, string> = {
  skip: "Saltar al contenido",
  navDiscover: "Descubrir",
  navFeatures: "Funciones",
  navCompatibility: "Compatibilidad",
  navDownload: "Descargar",
  getKelowa: "Obtener Kelowa",
  theme: "Tema de color",
  system: "Sistema",
  light: "Claro",
  dark: "Oscuro",
  copy: "Copiar",
  heroEyebrow: "Un catálogo abierto para el escritorio Linux",
  heroLine1: "Una tienda.",
  heroLine2: "Más allá de las distribuciones.",
  heroLead:
    "Descubre, instala y gestiona aplicaciones Linux de Flathub, GitHub Releases, AppImage y repositorios nativos. Todo en una experiencia de escritorio nativa.",
  viewGithub: "Ver en GitHub ↗",
  heroFacts: "Gratis y de código abierto · Creada con Rust y GPUI.",
  showcaseTitle: "Kelowa, en movimiento.",
  showcaseLead: "Un vistazo real a la aplicación de escritorio.",
  discoverTitle: "Descubre algo nuevo.",
  discoverLead:
    "Aplicaciones destacadas, populares, tendencias semanales de GitHub y lanzamientos recientes dan vida al catálogo.",
  discoverNote:
    "Kelowa crea vistas editoriales con iconos reales y adapta sus colores al contenido. Explora categorías y proyectos de código abierto.",
  sourcesTitle: "Una tienda. Todas tus fuentes.",
  sourcesLead:
    "Kelowa reúne fuentes de software compatibles y respeta las capacidades de cada backend.",
  sourceFlatpak: "Descubrir · instalar · actualizar",
  sourceAppimage: "Descubrir · integración de escritorio",
  sourceGithub: "Proyectos · archivos compatibles",
  sourceNative: "Backends de paquetes nativos",
  sourceAur: "Solo explorar e inspeccionar",
  sourcesNote:
    "Kelowa es una interfaz unificada sobre backends compatibles. No reemplaza el gestor de paquetes del sistema.",
  detailsEyebrow: "Detalles de aplicaciones",
  detailsTitle: "Conoce lo que vas a instalar.",
  detailsLead:
    "Lee la descripción, revisa capturas y comprueba el origen antes de elegir una acción de instalación disponible.",
  releasesTitle: "Más allá de los repositorios habituales.",
  releasesLead:
    "Descubre proyectos de GitHub, consulta sus lanzamientos y elige archivos compatibles con tu sistema.",
  releaseSearch: "Búsqueda",
  releaseDetails: "Detalles del lanzamiento",
  releasesNote:
    "La instalación depende del formato del archivo y del backend disponible en tu distribución.",
  localTitle: "Tus descargas, listas para instalar.",
  localLead:
    "Descubre AppImages, intégralas con tu escritorio o abre un paquete local desde el gestor de archivos. Kelowa confirma el archivo y selecciona un backend compatible.",
  localNote:
    "Los formatos disponibles dependen de tu distribución y de los backends instalados.",
  installationTitle: "Del descubrimiento a la instalación.",
  installationLead:
    "Sigue el progreso, revisa la cola y el historial, confirma la cancelación cuando corresponda, reintenta acciones compatibles y consulta errores.",
  installationNote:
    "«Cerrar al terminar» espera a que finalice la cola y mantiene Kelowa abierta si falla una operación.",
  updatesEyebrow: "Actualizaciones",
  updatesTitle: "Todo tu software, al día.",
  updatesLead:
    "Revisa actualizaciones de aplicaciones y del sistema compatibles con los backends disponibles. Kelowa también puede actualizar su instalación nativa de usuario.",
  updatesNote:
    "Las instalaciones de Kelowa mediante un gestor de paquetes deben actualizarse con ese gestor.",
  customTitle: "Tu escritorio. Tu estilo.",
  customLead:
    "Elige tema claro, oscuro o del sistema; ajusta el acento, la barra lateral y la densidad de interfaz.",
  customNote:
    "La opacidad de ventana y el desenfoque del fondo están disponibles cuando el compositor los admite.",
  compatTitle: "Una tienda. Muchas distribuciones.",
  compatLead:
    "Linux x86-64 en Wayland o X11, con una pila gráfica Vulkan funcional.",
  compatNote:
    "AUR solo permite explorar e inspeccionar archivos de compilación. Kelowa está en desarrollo temprano; la compatibilidad depende de la distribución, escritorio y backend. El binario nativo necesita glibc, libxcb, libxkbcommon y libxkbcommon-x11.",
  downloadEyebrow: "Instalar Kelowa",
  downloadTitle: "Empieza con un comando.",
  downloadLead:
    "El instalador oficial verifica el archivo del lanzamiento e instala Kelowa en tu directorio personal. Instalar Kelowa no requiere sudo.",
  guide: "Guía de instalación ↗",
  installerCode: "Código del instalador ↗",
  terminalLabel: "Terminal",
  downloadRequirements:
    "Linux x86-64 · Wayland o X11 · Vulkan · bibliotecas del sistema necesarias. Instalar otro software mediante gestores de paquetes del sistema puede requerir autorización administrativa.",
  manualDownload: "Descarga manual: tar.gz estable y SHA-256 ↗",
  commandsTitle: "Comandos habituales de Kelowa.",
  commandsLead: "Gestiona la instalación nativa de usuario desde una terminal.",
  commandVersion: "Muestra la versión instalada.",
  commandUpdate: "Comprueba e instala el último lanzamiento estable nativo.",
  commandUninstall:
    "Elimina la instalación de usuario; conserva ajustes y descargas.",
  faqTitle: "Preguntas frecuentes.",
  faqLead: "Respuestas prácticas sobre fuentes, instalación y compatibilidad.",
  qWhat: "¿Qué es Kelowa?",
  aWhat:
    "Una tienda de aplicaciones de escritorio Linux creada con Rust y GPUI para descubrir, instalar y gestionar software desde fuentes compatibles.",
  qDistros: "¿Qué distribuciones Linux son compatibles?",
  aDistros:
    "Kelowa tiene backends para Arch/CachyOS, Ubuntu/Debian, Fedora y openSUSE. La compatibilidad depende del sistema y sigue en desarrollo temprano.",
  qReplace: "¿Kelowa reemplaza mi gestor de paquetes?",
  aReplace:
    "No. Ofrece una interfaz unificada sobre backends de paquetes compatibles.",
  qGithub: "¿Kelowa puede instalar aplicaciones desde GitHub Releases?",
  aGithub:
    "Puede descubrir lanzamientos e instalar archivos compatibles cuando su formato y el backend lo permiten. No todos los archivos son instalables.",
  qAppimage: "¿Kelowa admite AppImage?",
  aAppimage:
    "Sí. Puede descubrir e instalar AppImages con integración de escritorio. Kelowa se distribuye actualmente como archivo tar.gz.",
  qLocal: "¿Puedo instalar paquetes locales?",
  aLocal:
    "Puedes abrir archivos AppImage, Flatpak, DEB, RPM y Pacman. La instalación depende de la distribución y del backend disponible.",
  qAur: "¿Kelowa instala paquetes AUR?",
  aAur: "No en la versión estable actual. AUR permite descubrir paquetes e inspeccionar archivos de compilación.",
  qSudo: "¿Kelowa requiere sudo?",
  aSudo:
    "Instalar Kelowa en tu directorio personal no lo requiere. Instalar software con gestores de paquetes del sistema puede requerir autorización administrativa.",
  qUpdate: "¿Cómo actualizo Kelowa?",
  aUpdate:
    "Usa la actualización nativa de la aplicación o kelowa --update para una instalación nativa de usuario. Las instalaciones gestionadas por paquetes deben actualizarse mediante ese gestor.",
  qBlur: "¿Por qué no puedo usar desenfoque u opacidad?",
  aBlur:
    "Esos efectos dependen del compositor. Kelowa desactiva las opciones cuando no puede detectar soporte fiable.",
  qFree: "¿Kelowa es gratis y de código abierto?",
  aFree: "Sí. El código es público en GitHub bajo GPL-3.0-or-later.",
  footerLine1: "Hecha para Linux.",
  footerLine2: "Creada para la libertad.",
  footerProject: "Proyecto",
  footerCommunity: "Comunidad",
  footerMore: "Más",
  docs: "Documentación",
  issues: "Reportar un error",
  contribute: "Contribuir",
  auraProject: "Aura, otro proyecto",
  footerNote: "Un catálogo abierto para el escritorio Linux.",
};
const imageAlts: Record<string, [string, string]> = {
  hero: [
    "Kelowa Discover with featured applications",
    "Kelowa Discover con aplicaciones destacadas",
  ],
  feed: [
    "Featured apps and discovery feed",
    "Aplicaciones destacadas y pantalla Descubrir",
  ],
  categories: [
    "Application categories in Kelowa",
    "Categorías de aplicaciones en Kelowa",
  ],
  details: [
    "Application details and install options",
    "Detalles de aplicación y opciones de instalación",
  ],
  "release-search": [
    "GitHub project search in Kelowa",
    "Búsqueda de proyectos de GitHub en Kelowa",
  ],
  "release-details": [
    "GitHub release details and assets",
    "Detalles y archivos de un lanzamiento de GitHub",
  ],
  installation: [
    "Installation progress and operation queue",
    "Progreso de instalación y cola de operaciones",
  ],
  updates: [
    "Available software updates",
    "Actualizaciones de software disponibles",
  ],
  sources: ["Configured software sources", "Fuentes de software configuradas"],
  dark: ["Kelowa dark theme", "Tema oscuro de Kelowa"],
  light: ["Kelowa light theme", "Tema claro de Kelowa"],
  appearance: [
    "Appearance settings in Kelowa",
    "Ajustes de apariencia de Kelowa",
  ],
};
const root = document.documentElement;
const english = new Map<string, string>();
document
  .querySelectorAll<HTMLElement>("[data-t]")
  .forEach((el) => english.set(el.dataset.t!, el.textContent || ""));
const languageButton =
  document.querySelector<HTMLButtonElement>("[data-language]");
const themeSelect = document.querySelector<HTMLSelectElement>(
  "[data-theme-select]",
);
const locale = () => (root.lang === "es" ? "es" : "en");
function applyLanguage(language: "en" | "es") {
  root.lang = language;
  try {
    localStorage.setItem("kelowa-language", language);
  } catch {}
  document.querySelectorAll<HTMLElement>("[data-t]").forEach((el) => {
    const key = el.dataset.t!;
    el.textContent =
      language === "es"
        ? es[key] || english.get(key) || ""
        : english.get(key) || "";
  });
  document
    .querySelectorAll<HTMLImageElement>("[data-media-asset]")
    .forEach((img) => {
      const frame = img.closest<HTMLElement>("[data-media-frame]");
      const url =
        frame?.dataset[language === "es" ? "mediaSrcEs" : "mediaSrcEn"];
      if (url && img.getAttribute("src") !== url) img.src = url;
      const id = frame?.dataset.mediaId;
      if (id && imageAlts[id])
        img.alt = imageAlts[id][language === "es" ? 1 : 0];
    });
  document
    .querySelectorAll("[data-lang]")
    .forEach((el) =>
      el.classList.toggle(
        "is-active",
        el.getAttribute("data-lang") === language,
      ),
    );
  languageButton?.setAttribute(
    "aria-label",
    language === "es" ? "Cambiar idioma" : "Change language",
  );
  document
    .querySelector("[data-menu]")
    ?.setAttribute(
      "aria-label",
      language === "es" ? "Navegación principal" : "Main navigation",
    );
  document
    .querySelector('[data-preview-group="theme"]')
    ?.setAttribute(
      "aria-label",
      language === "es"
        ? "Vista previa del tema de Kelowa"
        : "Kelowa theme preview",
    );
  document
    .querySelector('[data-preview-group="releases"]')
    ?.setAttribute(
      "aria-label",
      language === "es"
        ? "Vista previa de GitHub Releases"
        : "GitHub Releases preview",
    );
  themeSelect?.setAttribute(
    "aria-label",
    language === "es" ? "Tema de color" : "Color theme",
  );
  document
    .querySelector("[data-video]")
    ?.setAttribute(
      "aria-label",
      language === "es" ? "Video de Kelowa" : "Kelowa desktop showcase",
    );
  document
    .querySelectorAll<HTMLButtonElement>("[data-copy]")
    .forEach((button) =>
      button.setAttribute(
        "aria-label",
        (language === "es" ? "Copiar " : "Copy ") +
          (button.dataset.copy?.startsWith("curl")
            ? language === "es"
              ? "comando de instalación"
              : "installation command"
            : button.dataset.copy),
      ),
    );
}
function applyTheme(choice: string) {
  const mode =
    choice === "system"
      ? matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light"
      : choice;
  root.dataset.theme = mode;
  root.dataset.themeMode = choice;
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute("content", mode === "dark" ? "#111111" : "#ffffff");
  try {
    localStorage.setItem("kelowa-theme", choice);
  } catch {}
}
try {
  applyLanguage(localStorage.getItem("kelowa-language") === "es" ? "es" : "en");
  applyTheme(localStorage.getItem("kelowa-theme") || "system");
} catch {
  applyLanguage("en");
}
languageButton?.addEventListener("click", () =>
  applyLanguage(locale() === "en" ? "es" : "en"),
);
if (themeSelect) {
  themeSelect.value = root.dataset.themeMode || "system";
  themeSelect.addEventListener("change", () => applyTheme(themeSelect.value));
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (root.dataset.themeMode === "system") applyTheme("system");
});
const nav = document.querySelector<HTMLElement>("[data-site-nav]");
const menu = document.querySelector<HTMLElement>("[data-menu]");
const menuButton =
  document.querySelector<HTMLButtonElement>("[data-menu-toggle]");
function closeMenu() {
  menu?.removeAttribute("data-open");
  menuButton?.setAttribute("aria-expanded", "false");
  menuButton?.setAttribute(
    "aria-label",
    locale() === "es" ? "Abrir navegación" : "Open navigation",
  );
  document.body.removeAttribute("data-menu-open");
}
menuButton?.addEventListener("click", () => {
  const open = menuButton.getAttribute("aria-expanded") !== "true";
  menu?.toggleAttribute("data-open", open);
  menuButton.setAttribute("aria-expanded", String(open));
  menuButton.setAttribute(
    "aria-label",
    open
      ? locale() === "es"
        ? "Cerrar navegación"
        : "Close navigation"
      : locale() === "es"
        ? "Abrir navegación"
        : "Open navigation",
  );
  document.body.toggleAttribute("data-menu-open", open);
});
menu
  ?.querySelectorAll("a")
  .forEach((a) => a.addEventListener("click", closeMenu));
document.addEventListener("keydown", (e) => {
  if (
    e.key === "Escape" &&
    menuButton?.getAttribute("aria-expanded") === "true"
  ) {
    closeMenu();
    menuButton.focus();
  }
});
window.addEventListener("resize", () => {
  if (innerWidth > 820) closeMenu();
});
const updateNav = () => nav?.toggleAttribute("data-scrolled", scrollY > 12);
updateNav();
window.addEventListener("scroll", updateNav, { passive: true });
document
  .querySelectorAll<HTMLElement>("[data-preview-group]")
  .forEach((group) => {
    const name = group.dataset.previewGroup;
    group
      .querySelectorAll<HTMLButtonElement>("[data-preview]")
      .forEach((button) =>
        button.addEventListener("click", () => {
          group
            .querySelectorAll<HTMLButtonElement>("[data-preview]")
            .forEach((item) => {
              const active = item === button;
              item.classList.toggle("is-active", active);
              item.setAttribute("aria-pressed", String(active));
            });
          document
            .querySelector(`[data-stack="${name}"]`)
            ?.querySelectorAll<HTMLElement>("[data-panel]")
            .forEach((panel) => {
              const active = panel.dataset.panel === button.dataset.preview;
              panel.classList.toggle("is-active", active);
              panel.setAttribute("aria-hidden", String(!active));
            });
        }),
      );
  });
document.querySelectorAll<HTMLButtonElement>("[data-copy]").forEach((button) =>
  button.addEventListener("click", async () => {
    const status = button
      .closest(".download__layout,.commands")
      ?.querySelector<HTMLElement>("[data-copy-status]");
    try {
      await navigator.clipboard.writeText(button.dataset.copy || "");
      if (status)
        status.textContent =
          locale() === "es"
            ? "Copiado al portapapeles."
            : "Copied to clipboard.";
      button.textContent = locale() === "es" ? "Copiado" : "Copied";
      setTimeout(
        () => (button.textContent = locale() === "es" ? "Copiar" : "Copy"),
        1400,
      );
    } catch {
      if (status)
        status.textContent =
          locale() === "es"
            ? "No se pudo copiar. Selecciona el comando manualmente."
            : "Could not copy. Select the command manually.";
    }
  }),
);
const video = document.querySelector<HTMLVideoElement>("[data-video]");
if (video && "IntersectionObserver" in window) {
  new IntersectionObserver((entries) => {
    entries.forEach((entry) => {
      if (!entry.isIntersecting) video.pause();
    });
  }).observe(video);
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden) video?.pause();
});
if (
  "IntersectionObserver" in window &&
  !matchMedia("(prefers-reduced-motion: reduce)").matches
) {
  const observer = new IntersectionObserver(
    (entries) =>
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        const element = entry.target as HTMLElement;
        element.animate(
          [
            { opacity: 0.65, transform: "translateY(12px)" },
            { opacity: 1, transform: "translateY(0)" },
          ],
          { duration: 560, easing: "cubic-bezier(.2,.8,.2,1)" },
        );
        observer.unobserve(element);
      }),
    { threshold: 0.16 },
  );
  document
    .querySelectorAll<HTMLElement>(
      ".section-heading h2,.editorial__copy h2,.footer-top h2",
    )
    .forEach((element) => observer.observe(element));
}
