//! Application-specific visual building blocks.
//!
//! These compose the primitives from `kelowa-ui` into the shapes the store
//! needs: application cards, list rows, switches and section headers.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};

const EN: u8 = 0;
const ES: u8 = 1;
const PT_BR: u8 = 2;
static LANGUAGE: AtomicU8 = AtomicU8::new(EN);

pub fn set_language(language: &str) {
    let id = match language {
        "pt-BR" => PT_BR,
        "es" => ES,
        _ => EN,
    };
    LANGUAGE.store(id, Ordering::Relaxed);
}

pub fn language() -> &'static str {
    match LANGUAGE.load(Ordering::Relaxed) {
        ES => "es",
        PT_BR => "pt-BR",
        _ => "en",
    }
}

pub fn is_pt_br() -> bool {
    LANGUAGE.load(Ordering::Relaxed) == PT_BR
}

pub fn installed_version(version: &str) -> String {
    if version.is_empty() {
        tr("Unknown")
    } else if version.starts_with(['v', 'V']) {
        version.to_string()
    } else {
        format!("v{version}")
    }
}

pub fn tr(text: &str) -> String {
    match LANGUAGE.load(Ordering::Relaxed) {
        PT_BR => return crate::pt_br::tr(text),
        ES => {}
        _ => return text.to_string(),
    }
    match text {
        "Translate descriptions automatically" => "Traducir descripciones automáticamente",
        "When enabled, automatically sends public descriptions to MyMemory. Manual translation remains available on details pages." => "Al activarla, envía automáticamente descripciones públicas a MyMemory. La traducción manual sigue disponible en los detalles.",
        "Translated with MyMemory" => "Traducido con MyMemory",
        "Original description" => "Descripción original",
        "View original" => "Ver original",
        "View translation" => "Ver traducción",
        "Translating…" => "Traduciendo…",
        "Another translation is in progress…" => "Hay otra traducción en curso…",
        "Translate description" => "Traducir descripción",
        "Sends the description to MyMemory to translate it into Portuguese." => "Envía la descripción a MyMemory para traducirla al portugués.",
        "Sends the description to MyMemory to translate it into Spanish." => "Envía la descripción a MyMemory para traducirla al español.",
        "Could not translate. Try again later." => "No se pudo traducir. Inténtalo de nuevo más tarde.",
        "MyMemory free limit reached. Try again later." => "Se alcanzó el límite gratuito de MyMemory. Inténtalo de nuevo más tarde.",
        "(partial translation)" => "(traducción parcial)",
        "Convert" => "Convertir",
        "Convert DEB/RPM to AppImage" => "Convertir DEB/RPM a AppImage",
        "Kelowa may download a SHA-256-verified AppImage runtime." => "Kelowa puede descargar un runtime AppImage verificado mediante SHA-256.",
        "Only convert trusted packages. No installation scripts will run. Homebrew libraries may be copied. The result is saved in Downloads and may not work on other systems." => "Convierte solo paquetes de confianza. No se ejecutarán scripts de instalación. Se podrán copiar bibliotecas de Homebrew. El archivo se guardará en Descargas y podría no funcionar en otros sistemas.",
        "Discover" => "Descubrir", "Categories" => "Categorías", "Installed" => "Instaladas",
        "Updates" => "Actualizaciones", "Sources" => "Fuentes", "Downloads" => "Descargas",
        "Settings" => "Ajustes", "About" => "Acerca de", "Search results" => "Resultados de búsqueda",
        "Application" => "Aplicación", "General" => "General", "Appearance" => "Apariencia",
        "Language" => "Idioma", "Change the interface language immediately." => "Cambia el idioma de la interfaz al instante.",
        "Behavior" => "Comportamiento", "Data" => "Datos", "System" => "Sistema",
        "Dark" => "Oscuro", "Light" => "Claro", "Comfortable" => "Cómoda", "Compact" => "Compacta",
        "Density" => "Densidad", "Animations" => "Animaciones", "Frosted glass" => "Vidrio esmerilado",
        "Window opacity" => "Opacidad de la ventana", "Restore default appearance" => "Restaurar apariencia",
        "Restore defaults" => "Restaurar valores", "Collapse the sidebar" => "Contraer barra lateral",
        "Show pre-releases" => "Mostrar versiones preliminares", "Catalog refresh" => "Actualización del catálogo",
        "Refresh catalog" => "Actualizar catálogo", "Clear downloads" => "Borrar descargas",
        "Clear search" => "Limpiar búsqueda", "Refresh catalog and installed packages" => "Actualizar catálogo y paquetes instalados",
        "Cancel queued installation" => "Cancelar instalación en cola",
        "Searching Flatpak applications" => "Buscando aplicaciones Flatpak",
        "Open downloads folder" => "Abrir carpeta de descargas", "Delete all downloads" => "Borrar todas las descargas", "Delete" => "Borrar", "Remove record" => "Quitar registro",
        "Install local file" => "Instalar archivo local", "Choose packages" => "Elegir paquetes", "Show in folder" => "Mostrar en carpeta", "Delete file" => "Borrar archivo",
        "Install a local package or download a release to see it here." => "Instala un paquete local o descarga una versión para verla aquí.",
        "Recently updated" => "Actualizadas recientemente", "Discover on GitHub" => "Descubrir en GitHub",
        "Explore GitHub" => "Explorar GitHub",
        "Trending on GitHub" => "Tendencias en GitHub",
        "Trending on Flathub" => "Tendencias en Flathub",
        "View all" => "Ver todas",
        "Load more" => "Cargar más",
        "Collection order" => "Orden de la colección",
        "week" => "semana", "month" => "mes",
        "Popular on Flathub" => "Populares en Flathub",
        "Explore AppImage" => "Explorar AppImage",
        "This week" => "Esta semana", "This month" => "Este mes",
        "Stars gained this week" => "Estrellas ganadas esta semana",
        "Stars gained this month" => "Estrellas ganadas este mes",
        "Back to top" => "Volver arriba",
        "View app" => "Ver aplicación", "View details" => "Ver detalles",
        "Loading GitHub trends" => "Cargando tendencias de GitHub",
        "Browse by category" => "Explorar por categoría", "Screenshots" => "Capturas",
        "Explore all categories" => "Ver todas las categorías",
        "Sort" => "Ordenar", "Managed applications" => "Aplicaciones gestionadas",
        "System packages" => "Paquetes del sistema", "In progress" => "En curso",
        "Completed" => "Completadas", "Failed" => "Fallidas",
        "No applications in this category" => "No hay aplicaciones en esta categoría",
        "Try another Flathub category or use global search." => "Prueba otra categoría de Flathub o usa la búsqueda global.",
        "All sources" => "Todas las fuentes", "All" => "Todas",
        "No indexed AppImage entries have matching category metadata." => "No hay entradas AppImage indexadas con metadatos de categoría coincidentes.",
        "Try clearing the search or selecting another source." => "Prueba a limpiar la búsqueda o elegir otra fuente.",
        "AppImage catalog unavailable" => "Catálogo AppImage no disponible",
        "Loading AppImage catalog" => "Cargando catálogo AppImage",
        "GitHub Releases are available through search; this source has no indexed category catalog." => "GitHub Releases está disponible mediante la búsqueda; esta fuente no tiene un catálogo indexado por categorías.",
        "Search GitHub" => "Buscar en GitHub",
        "GitHub search" => "Buscar en GitHub",
        "Grid view" => "Vista de cuadrícula", "List view" => "Vista de lista",
        "Loading application catalogs" => "Cargando catálogos de aplicaciones",
        "Search categories..." => "Buscar categorías...", "Search applications..." => "Buscar aplicaciones...",
        "Search and inspect PKGBUILDs from global search." => "Busca e inspecciona PKGBUILDs desde la búsqueda global.",
        "Detection is available; package management is not implemented." => "La detección está disponible; la gestión de paquetes aún no.",
        "Flatpak installed" => "Flatpak instalado",
        "flatpak is not installed" => "Flatpak no está instalado",
        "dpkg and apt-get are available" => "dpkg y apt-get están disponibles",
        "apt-get or dpkg-query is not installed" => "Falta apt-get o dpkg-query",
        "pacman is available" => "pacman está disponible",
        "pacman is not installed" => "pacman no está instalado",
        "AUR search is available on this system" => "La búsqueda en AUR está disponible en este sistema",
        "requires an Arch-based system with pacman" => "Requiere una distribución basada en Arch con pacman",
        "dnf is available" => "dnf está disponible",
        "dnf is not installed" => "dnf no está instalado",
        "zypper is available" => "zypper está disponible",
        "zypper is not installed" => "zypper no está instalado",
        "AppImages are integrated through XDG" => "AppImage se integra mediante XDG",
        "Public GitHub API; set GITHUB_TOKEN for a higher rate limit" => "API pública de GitHub; GITHUB_TOKEN aumenta el límite de solicitudes",
        "Search only" => "Solo búsqueda",
        "Linux system" => "Sistema Linux",
        "Authorization" => "Autorización",
        "Polkit agent detected" => "Agente Polkit detectado",
        "No Polkit agent detected" => "No se detectó un agente Polkit",
        "Not available" => "No disponible",
        "Enabled" => "Activada", "Disabled" => "Desactivada",
        "Detected on this computer" => "Detectadas en este equipo",
        "Refresh detection and metadata" => "Actualizar detección y metadatos",
        "Detecting this system and its package sources" => "Detectando el sistema y sus fuentes de paquetes",
        "Available on this system" => "Disponibles en este sistema",
        "Detected from installed tools" => "Detectadas a partir de herramientas instaladas",
        "Other supported sources" => "Otras fuentes compatibles",
        "Install the listed requirements, then refresh detection." => "Instala los requisitos indicados y vuelve a actualizar la detección.",
        "Project page" => "Página del proyecto", "Install" => "Instalar", "Open" => "Abrir",
        "Remove" => "Eliminar", "Download" => "Descargar", "Search" => "Buscar",
        "installed" => "Instalada", "downloaded" => "Descargada",
        "installing" => "Instalando", "downloading" => "Descargando",
        "failed" => "Fallida", "cancelled" => "Cancelada", "verified" => "Verificada",
        "License" => "Licencia", "Version" => "Versión", "Source" => "Origen", "Unknown" => "Desconocida",
        "Description" => "Descripción", "Files" => "Archivos",
        "Recommended" => "Recomendado", "SHA-256 published" => "SHA-256 publicado",
        "Update available" => "Actualización disponible",
        "Updating" => "Actualizando",
        "View all files" => "Ver todos los archivos",
        "This is a prerelease" => "Esta es una versión preliminar",
        "Other architecture" => "Otra arquitectura",
        "Package architecture:" => "Arquitectura del paquete:",
        "Requires" => "Requiere",
        "Runtime requirement" => "Requisito de ejecución",
        "More actions" => "Más acciones",
        "Copy identifier" => "Copiar identificador",
        "Published SHA-256" => "SHA-256 publicado",
        "Download size" => "Tamaño de descarga", "GitHub stars" => "Estrellas de GitHub",
        "Flathub installs" => "Instalaciones de Flathub", "Project website" => "Sitio del proyecto",
        "View GitHub release" => "Ver versión en GitHub", "GitHub downloads" => "Descargas de GitHub",
        "About this project" => "Acerca del proyecto", "Release version" => "Versión publicada",
        "Read more" => "Leer más", "Show less" => "Mostrar menos",
        "Latest version" => "Última versión", "Software updates" => "Actualizaciones",
        "FEATURED APP" => "APP DESTACADA", "Search the whole store" => "Busca en toda la tienda",
        "Type at least two characters above to search Flatpak, GitHub and your enabled system repositories." => "Escribe al menos dos caracteres para buscar en Flatpak, GitHub y los repositorios del sistema.",
        "No Flatpak match. Check GitHub and system packages below." => "No hay coincidencias en Flatpak. Revisa GitHub y los paquetes del sistema.",
        "Show every system package" => "Mostrar todos los paquetes del sistema",
        "Include libraries and command-line tools reported by installed package managers." => "Incluye bibliotecas y herramientas de terminal.",
        "System upgrade" => "Actualizar sistema", "Ready to install on this device" => "Lista para instalar en este equipo",
        "Upgrade the entire system?" => "¿Actualizar todo el sistema?",
        "Loading application metadata" => "Cargando metadatos de aplicaciones",
        "No compatible installer is available for this device. You can still download release files." => "No hay un instalador compatible con este equipo. Puedes descargar los archivos publicados.",
        "This project has no published release. You can still read its README and view screenshots." => "Este proyecto no tiene versiones publicadas. Puedes leer el README y ver sus capturas.",
        "ASSETS" => "ARCHIVOS", "This release does not publish any downloadable assets." => "Esta versión no ofrece archivos descargables.",
        "Loading project screenshots…" => "Cargando capturas del proyecto…",
        "Loading project README…" => "Cargando README del proyecto…",
        "Accent color" => "Color de acento", "Used for actions, selection and progress." => "Se usa en acciones, selección y progreso.",
        "Custom accent color" => "Color de acento personalizado",
        "Pick any color. It is saved as a hex value." => "Elige cualquier color. Se guarda como valor hexadecimal.",
        "Comfortable gives cards and pages more room." => "Da más espacio a tarjetas y páginas.",
        "Spring transitions for the sidebar and short fades for panels." => "Transiciones de la barra lateral y fundidos breves de paneles.",
        "Compositor blur is visible when background opacity is below 100%." => "El desenfoque se ve con opacidad inferior al 100 %.",
        "Unavailable: this desktop does not expose a supported background blur protocol." => "Este escritorio no ofrece un protocolo de desenfoque compatible.",
        "Unavailable" => "No disponible", "Adjust the window background from 0% to 100%. Text and controls stay readable." => "Ajusta el fondo de la ventana entre 0 % y 100 %.",
        "Reset colors, density, sidebar and window effects." => "Restablece colores, densidad, barra lateral y efectos.",
        "Keep every icon and show its label on hover." => "Conserva los iconos y muestra su nombre al pasar el cursor.",
        "Include GitHub releases marked as pre-release when matching updates." => "Incluye versiones preliminares de GitHub.",
        "How often the Flathub AppStream metadata is checked." => "Frecuencia de revisión de metadatos de Flathub.",
        "Fresh releases and improvements" => "Novedades y mejoras recientes",
        "The catalog is empty" => "El catálogo está vacío",
        "Select a Flatpak remote in Sources, then refresh the catalog in Settings." => "Selecciona un repositorio Flatpak en Fuentes y actualiza el catálogo desde Ajustes.",
        "Nothing installed yet" => "Aún no hay aplicaciones instaladas",
        "Applications you install through Kelowa, Flatpak or your package manager appear here with their real version and size." => "Las aplicaciones instaladas con Kelowa, Flatpak o el gestor de paquetes aparecerán aquí con su versión y tamaño.",
        "Update center" => "Centro de actualizaciones",
        "Updates are ready" => "Hay actualizaciones disponibles",
        "No updates listed" => "No hay actualizaciones disponibles",
        "Refresh to check enabled package managers for available updates." => "Actualiza para buscar versiones nuevas en los gestores de paquetes habilitados.",
        "Package sources" => "Fuentes de paquetes",
        "System information" => "Información del sistema",
        "Package managers" => "Gestores de paquetes",
        "Switches control use in Kelowa" => "Los interruptores controlan el uso en Kelowa",
        "Catalogs and additional sources" => "Catálogos y fuentes adicionales",
        "Configured repositories" => "Repositorios configurados",
        "Other compatible managers" => "Otros gestores compatibles",
        "not detected" => "no detectado",
        "not detected (plural)" => "no detectados",
        "repository" => "repositorio", "repositories" => "repositorios",
        "Detect managers" => "Detectar gestores",
        "Detecting managers…" => "Detectando gestores…",
        "Refresh catalog metadata" => "Actualizar metadatos del catálogo",
        "Update Flatpak metadata" => "Actualizar metadatos Flatpak",
        "Updating Flatpak…" => "Actualizando Flatpak…",
        "Refreshing the Flathub catalog" => "Actualizando el catálogo de Flathub",
        "Update AppImage catalogs" => "Actualizar catálogos AppImage",
        "Updating AppImage…" => "Actualizando AppImage…",
        "Native manager" => "Gestor nativo", "Technical details" => "Detalles técnicos",
        "Availability" => "Disponibilidad", "Detection" => "Detección",
        "Catalog error" => "Error del catálogo",
        "Detected" => "Detectado", "Not detected" => "No detectado",
        "Enabled in Kelowa" => "Activado en Kelowa",
        "Disabled in Kelowa" => "Desactivado en Kelowa",
        "Show details" => "Mostrar detalles", "Hide details" => "Ocultar detalles",
        "Capabilities" => "Funciones", "Catalog" => "Catálogo",
        "Search packages" => "Buscar paquetes",
        "Search on demand; no global index" => "Búsqueda bajo demanda; sin índice global",
        "Flatpak repositories and installed applications" => "Repositorios Flatpak y aplicaciones instaladas",
        "Official distribution repositories" => "Repositorios oficiales de la distribución",
        "Community packages · search only" => "Paquetes comunitarios · solo búsqueda",
        "Portable applications and the PkgForge catalog" => "Aplicaciones portátiles y catálogo de PkgForge",
        "Project search and release files on demand" => "Búsqueda de proyectos y archivos publicados bajo demanda",
        "Desktop applications" => "Aplicaciones de escritorio",
        "User installation" => "Instalación de usuario", "System installation" => "Instalación del sistema",
        "Other installation" => "Otra instalación",
        "Enabled in Flatpak" => "Habilitado en Flatpak", "Disabled in Flatpak" => "Deshabilitado en Flatpak",
        "Catalog selected" => "Catálogo seleccionado", "Use as catalog" => "Usar como catálogo",
        "Catalog name selected" => "Nombre de catálogo seleccionado",
        "Kelowa selects this catalog by remote name across installations." => "Kelowa selecciona este catálogo por nombre de repositorio en ambas instalaciones.",
        "Repository details" => "Detalles del repositorio", "Identifier" => "Identificador",
        "Loading Flatpak repositories" => "Cargando repositorios Flatpak",
        "No Flatpak repositories configured" => "No hay repositorios Flatpak configurados",
        "Repositories installed in Flatpak appear here." => "Aquí aparecen los repositorios configurados en Flatpak.",
        "URL" => "URL", "Options" => "Opciones", "Copy URL" => "Copiar URL",
        "Indexed applications" => "Aplicaciones indexadas",
        "Activity" => "Actividad", "Installs, updates and downloads" => "Instalaciones, actualizaciones y descargas",
        "Queued" => "En espera", "completed" => "Completada", "interrupted" => "Interrumpida",
        "Kelowa closed before this operation finished" => "Kelowa se cerró antes de terminar esta operación",
        "Operation cancelled" => "Operación cancelada",
        "Starting" => "Iniciando",
        "Preparing" => "Preparando",
        "Downloading" => "Descargando",
        "Installing" => "Instalando",
        "Removing" => "Desinstalando",
        "Verifying" => "Verificando",
        "Finishing" => "Finalizando",
        "Interrupted when Kelowa closed" => "Interrumpida al cerrarse Kelowa",
        "Setting up Flathub" => "Preparando Flathub",
        "Updating Kelowa" => "Actualizando Kelowa",
        "Upgrading the system and installing flatpak" => "Actualizando el sistema e instalando Flatpak",
        "Updating system packages" => "Actualizando paquetes del sistema",
        "Upgrading system (pacman -Syu)" => "Actualizando el sistema (pacman -Syu)",
        "Adding Flathub to your user installation" => "Añadiendo Flathub a tu instalación de usuario",
        "No supported system package manager was detected. Install Flatpak with your distribution's software manager, then retry." => "No se detectó un gestor de paquetes compatible. Instala Flatpak con el gestor de tu distribución y vuelve a intentarlo.",
        "Polkit (`pkexec`) is not available, so Kelowa cannot request administrator access. Install polkit for your distribution and retry." => "Polkit (`pkexec`) no está disponible, así que Kelowa no puede pedir permisos de administrador. Instala polkit para tu distribución y vuelve a intentarlo.",
        "System transaction in progress" => "Transacción del sistema en curso",
        "Cancel" => "Cancelar", "Remove from queue" => "Quitar de la cola", "Retry" => "Reintentar", "Set up Flathub" => "Configurar Flathub",
        "Flatpak remotes" => "Repositorios Flatpak",
        "Use catalog" => "Usar catálogo",
        "This system" => "Este sistema",
        "Kernel" => "Núcleo",
        "Session" => "Sesión",
        "Distribution version" => "Versión de distribución",
        "Architecture" => "Arquitectura",
        "Desktop" => "Escritorio",
        "No Polkit authentication agent was found in this session. Installing system packages needs an agent such as polkit-gnome or a desktop that provides one." => "No se encontró un agente de autenticación Polkit. Para instalar paquetes del sistema se necesita un agente, como polkit-gnome o el que incluya el escritorio.",
        "Kelowa never runs downloaded scripts. Flatpak and system packages are installed by their own package managers through Polkit; AppImages are inspected without execution and integrated with a desktop entry." => "Kelowa nunca ejecuta scripts descargados. Flatpak y los paquetes del sistema se instalan con sus propios gestores mediante Polkit; las AppImage se inspeccionan sin ejecutarlas y se integran en el escritorio.",
        "No downloads yet" => "Aún no hay descargas",
        "Release assets and AppImages downloaded by Kelowa are recorded here with their checksum and status." => "Aquí aparecen los archivos de versiones y las AppImage descargadas con su suma de verificación y estado.",
        "Previous apps" => "Aplicaciones anteriores",
        "Next apps" => "Aplicaciones siguientes",
        "Featured on Flathub" => "Destacadas en Flathub",
        "Essential apps" => "Aplicaciones esenciales",
        "More trending on Flathub" => "Más tendencias en Flathub",
        "Trending on GitHub this week" => "En tendencia en GitHub esta semana",
        "Trending on GitHub this month" => "En tendencia en GitHub este mes",
        "Review project releases" => "Revisar versiones de proyectos",
        "GitHub releases are not updated automatically by this center." => "Este centro no actualiza automáticamente las versiones de GitHub.",
        "Review releases" => "Revisar versiones",
        "Project releases" => "Versiones de proyectos",
        "Projects" => "Proyectos",
        "No description" => "Sin descripción",
        "Archived" => "Archivado",
        "Detection only" => "Solo detección",
        "From the repositories on this computer" => "De los repositorios de este equipo",
        "Arch User Repository" => "Repositorio de usuarios de Arch",
        "Search AUR" => "Buscar en AUR",
        "Review build files" => "Revisar archivos de compilación",
        "Your apps. Your Linux. Your choice." => "Tus aplicaciones. Tu Linux. Tú decides.",
        "Reading package databases" => "Leyendo las bases de datos de paquetes",
        "Searching GitHub projects" => "Buscando proyectos en GitHub",
        "Loading applications in this category" => "Cargando aplicaciones de esta categoría",
        "Talking to the GitHub API" => "Conectando con la API de GitHub",
        "Loading project screenshots" => "Cargando capturas del proyecto",
        "Loading project README" => "Cargando el README del proyecto",
        "GitHub Releases is disabled" => "GitHub Releases está desactivado",
        "Enable GitHub Releases in Sources to browse repositories." => "Activa GitHub Releases en Fuentes para explorar repositorios.",
        "Searching AUR…" => "Buscando en AUR…",
        "No categories yet" => "Aún no hay categorías",
        "Categories are derived from the Flathub AppStream catalog. They appear once the catalog has been downloaded." => "Las categorías se obtienen del catálogo AppStream de Flathub y aparecen cuando se descarga.",
        "GitHub projects" => "Proyectos de GitHub",
        "Release page" => "Página de la versión",
        "Selected for this device" => "Seleccionado para este equipo",
        "No checksum" => "Sin suma de verificación",
        "Not published" => "Sin publicar",
        "Not declared" => "No declarada",
        "All categories" => "Todas las categorías",
        "All applications" => "Todas las aplicaciones",
        "Update" => "Actualizar",
        "Upgrade" => "Actualizar",
        "Clear history" => "Borrar historial",
        "Refresh metadata" => "Actualizar metadatos",
        "Previous" => "Anterior",
        "Next" => "Siguiente",
        _ => text,
    }.to_string()
}

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use kelowa_core::model::{AppEntry, Backend, InstalledApp};
use kelowa_ui::{ACCENT, ERROR, TEXT, TEXT_MUTED, alpha, color};

/// The same header geometry is used by catalogue entries and GitHub projects.
/// Callers provide their own icon and actions so provider capabilities stay in
/// the page controller rather than leaking into this visual component.
pub fn detail_header(
    icon: AnyElement,
    name: String,
    developer: String,
    summary: String,
    tags: Div,
    actions: Div,
) -> Div {
    div()
        .v_flex()
        .w_full()
        .min_w(px(0.))
        .gap_3()
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .items_center()
                .gap_4()
                .child(icon)
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w(px(180.))
                        .gap_1()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(29.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(color(TEXT))
                                .child(name),
                        )
                        .when(!developer.is_empty(), |column| {
                            column.child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(color(TEXT_MUTED))
                                    .child(developer),
                            )
                        })
                        .child(tags),
                )
                .child(actions),
        )
        .when(!summary.trim().is_empty(), |header| {
            header.child(
                div()
                    .max_w(px(760.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .text_color(color(TEXT_MUTED))
                    .child(summary),
            )
        })
}

pub fn detail_metric(value: String, caption: &'static str) -> Div {
    div()
        .v_flex()
        .min_w(px(125.))
        .gap_1()
        .child(
            div()
                .truncate()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color(TEXT))
                .child(value),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_MUTED))
                .child(tr(caption)),
        )
}

pub const CARD_WIDTH: f32 = 204.0;

pub use kelowa_ui::{divider, meta_row};

pub fn icon(name: IconName, size: f32, tint: Hsla) -> Icon {
    Icon::new(name).size(px(size)).text_color(tint)
}

pub fn icon_button(id: impl Into<ElementId>, name: IconName) -> Stateful<Div> {
    icon_button_sized(id, name, 15.)
}

pub fn icon_button_sized(id: impl Into<ElementId>, name: IconName, size: f32) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .aria_label(format!("{name:?}"))
        .size(px(36.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .text_color(color(TEXT_MUTED))
        .hover(|style| style.bg(alpha(0xFFFFFF, 0.06)).text_color(color(TEXT)))
        .active(|style| style.bg(alpha(0xFFFFFF, 0.12)).size(px(35.)))
        .focus(|style| style.border_1().border_color(color(ACCENT)))
        .child(icon(name, size, color(TEXT)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTone {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

/// A compact button with real hover and active states.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tone: ButtonTone,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let action_icon = if label.starts_with("Sort:") || label.starts_with("Ordenar:") {
        Some(IconName::List)
    } else {
        match label.as_ref() {
            "Open" => Some(IconName::Play),
            "Open downloads folder" => Some(IconName::FolderOpen),
            "Detect managers"
            | "Detecting managers…"
            | "Updating Flatpak…"
            | "Update Flatpak metadata"
            | "Updating AppImage…"
            | "Update AppImage catalogs" => Some(IconName::RefreshCw),
            "All categories" => Some(IconName::ArrowLeft),
            "Search AUR" => Some(IconName::Search),
            "Rows" | "Filas" => Some(IconName::List),
            "Grid" | "Cuadrícula" => Some(IconName::LayoutGrid),
            "GitHub" => Some(IconName::Globe),
            "YouTube" => Some(IconName::Play),
            "Donate with PayPal" | "Donar con PayPal" => Some(IconName::Heart),
            _ => None,
        }
    };
    let label = tr(label.as_ref());
    let on_accent = crate::featured::contrast_text(kelowa_ui::theme::current_accent_hex());
    let icon_color = match tone {
        ButtonTone::Primary => on_accent,
        ButtonTone::Danger => ERROR,
        ButtonTone::Ghost => TEXT,
        ButtonTone::Secondary => TEXT,
    };
    let base = div()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .aria_label(label.clone())
        .h(px(32.))
        .px(px(13.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .rounded(px(8.))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .active(|style| style.h(px(31.)).px(px(11.)))
        .when_some(action_icon, |button, name| {
            button.child(icon(
                name,
                17.,
                if matches!(tone, ButtonTone::Primary) {
                    rgb(icon_color).into()
                } else {
                    color(icon_color)
                },
            ))
        });
    match tone {
        ButtonTone::Primary => base
            .bg(color(ACCENT))
            .text_color(rgb(on_accent))
            .hover(|style| style.bg(kelowa_ui::theme::mix(ACCENT, 0xFFFFFF, 0.12)))
            .active(|style| style.bg(kelowa_ui::theme::mix(ACCENT, 0x000000, 0.12)))
            .child(label),
        ButtonTone::Secondary => base
            .bg(alpha(0xFFFFFF, 0.06))
            .border_1()
            .border_color(kelowa_ui::theme::outline())
            .text_color(color(TEXT))
            .hover(|style| style.bg(alpha(0xFFFFFF, 0.1)))
            .active(|style| style.bg(alpha(0xFFFFFF, 0.14)))
            .child(label),
        ButtonTone::Danger => base
            .bg(alpha(ERROR, 0.14))
            .border_1()
            .border_color(alpha(ERROR, 0.25))
            .text_color(color(ERROR))
            .hover(|style| style.bg(alpha(ERROR, 0.22)))
            .child(label),
        ButtonTone::Ghost => base
            .text_color(color(TEXT_MUTED))
            .hover(|style| style.bg(alpha(0xFFFFFF, 0.06)).text_color(color(TEXT)))
            .child(label),
    }
}

/// Pill-shaped label used for backends, versions and status.
pub fn tag(label: impl Into<SharedString>, tint: Hsla, background: Hsla) -> Div {
    div()
        .h_flex()
        .h(px(20.))
        .px(px(7.))
        .rounded(px(5.))
        .bg(background)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint)
        .child(tr(label.into().as_ref()))
}

pub fn backend_tag(backend: Backend) -> Div {
    tag(backend.label(), color(TEXT_MUTED), alpha(0xFFFFFF, 0.045))
}

pub fn installed_tag() -> Div {
    tag("Installed", color(TEXT_MUTED), alpha(0xFFFFFF, 0.045))
}

/// Application tile used in every grid.
#[allow(clippy::too_many_arguments)]
pub fn app_card(
    entry: &AppEntry,
    icon_path: Option<PathBuf>,
    card_width: f32,
    selected: bool,
    hovered: bool,
    action: Option<AnyElement>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let background = if selected {
        alpha(ACCENT, 0.09)
    } else {
        kelowa_ui::theme::card_surface()
    };
    let border = kelowa_ui::theme::app_card_outline();
    let card_icon = match icon_path {
        Some(path) => kelowa_ui::app_icon(Some(path), &entry.name, 62.),
        None if entry.backend == Backend::GitHub => div()
            .size(px(62.))
            .flex_shrink_0()
            .rounded(px(14.))
            .bg(alpha(0xFFFFFF, 0.045))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(IconName::Github, 30., color(TEXT)))
            .into_any_element(),
        None => kelowa_ui::app_icon(None, &entry.name, 62.),
    };
    div()
        .id(entry.key.clone())
        .v_flex()
        .w(px(card_width))
        .flex_shrink_0()
        .min_h(px(174.))
        .p(px(15.))
        .gap_3()
        .items_center()
        .rounded(px(14.))
        .bg(background)
        .border_1()
        .border_color(border)
        .cursor_pointer()
        .hover(|style| {
            style.bg(if selected {
                alpha(ACCENT, 0.12)
            } else {
                kelowa_ui::theme::card_hover_surface()
            })
        })
        .on_click(on_click)
        .on_hover(on_hover)
        .child(div().flex().justify_center().w_full().child(card_icon))
        .child(
            div().v_flex().gap_1().w_full().items_center().child(
                div()
                    .w_full()
                    .truncate()
                    .text_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color(TEXT))
                    .child(entry.name.clone()),
            ),
        )
        .when_some(entry.categories.first(), |card, category| {
            card.child(
                div()
                    .truncate()
                    .text_center()
                    .text_size(px(10.5))
                    .text_color(color(TEXT_MUTED))
                    .child(tr(&kelowa_catalog::flathub::category_label(category))),
            )
        })
        .when_some(action, |card, action| card.child(action))
        .with_spring(
            format!("card-border-{}", entry.key),
            SpringAnimation::new(SpringConfig::new(280., 32., 1.))
                .to(if hovered { 1.0 } else { 0.0 })
                .from(0.0),
            move |card, value| {
                if hovered {
                    card.border_color(alpha(ACCENT, 0.15 + value * 0.85))
                } else {
                    card.border_color(kelowa_ui::theme::app_card_outline())
                }
            },
        )
        .into_any_element()
}

/// Compact horizontal application tile used by category browsing.
#[allow(clippy::too_many_arguments)]
pub fn app_card_compact(
    entry: &AppEntry,
    icon_path: Option<PathBuf>,
    selected: bool,
    _hovered: bool,
    list_view: bool,
    card_width: f32,
    action: Option<AnyElement>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_hover: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let background = if selected {
        alpha(ACCENT, 0.08)
    } else {
        kelowa_ui::theme::card_surface()
    };
    let icon = kelowa_ui::app_icon(icon_path, &entry.name, 48.);
    let provider = entry
        .catalog_provider
        .as_ref()
        .or(entry.origin.as_ref())
        .cloned();
    div()
        .id(format!("category-app-{}", entry.key))
        .h_flex()
        .when(list_view, |card| card.w_full().h(px(96.)))
        .when(!list_view, |card| card.w(px(card_width)).h(px(126.)))
        .flex_shrink_0()
        .items_center()
        .gap(px(12.))
        .p(px(12.))
        .rounded(px(10.))
        .bg(background)
        .border_1()
        .border_color(kelowa_ui::theme::app_card_outline())
        .cursor_pointer()
        .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
        .on_click(on_click)
        .on_hover(on_hover)
        .child(icon)
        .child(
            div()
                .v_flex()
                .flex_1()
                .h_full()
                .justify_between()
                .min_w(px(0.))
                .gap(px(5.))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(TEXT))
                        .child(entry.name.clone()),
                )
                .when(!entry.summary.trim().is_empty(), |this| {
                    this.child(
                        div()
                            .w_full()
                            .line_clamp(if list_view { 1 } else { 2 })
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(color(TEXT_MUTED))
                            .child(entry.summary.clone()),
                    )
                })
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .w_full()
                        .child(
                            div()
                                .h_flex()
                                .min_w(px(0.))
                                .gap(px(4.))
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .text_color(color(TEXT_MUTED))
                                        .child(entry.backend.label()),
                                )
                                .when_some(
                                    provider.filter(|provider| {
                                        list_view
                                            && !provider.eq_ignore_ascii_case("flathub")
                                            && !provider.eq_ignore_ascii_case("appimage vault")
                                    }),
                                    |row, provider| {
                                        row.child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(color(TEXT_MUTED))
                                                .child("·"),
                                        )
                                        .child(
                                            div()
                                                .max_w(px(130.))
                                                .truncate()
                                                .text_size(px(10.))
                                                .text_color(color(TEXT_MUTED))
                                                .child(provider.clone()),
                                        )
                                    },
                                ),
                        )
                        .when_some(action, |this, action| this.child(action)),
                ),
        )
        .into_any_element()
}

/// A wide row used for installed packages, updates and downloads.
pub fn app_row(
    id: impl Into<ElementId>,
    entry: &InstalledApp,
    icon_path: Option<PathBuf>,
    actions: impl IntoElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .h_flex()
        .flex_wrap()
        .w_full()
        .min_w(px(0.))
        .gap_3()
        .px(px(14.))
        .py(px(11.))
        .rounded(px(12.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
        .child(kelowa_ui::app_icon(icon_path, &entry.name, 48.))
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap_1()
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT))
                                .child(entry.name.clone()),
                        )
                        .when(!entry.version.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child(entry.version.clone()),
                            )
                        }),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(11.5))
                        .text_color(color(TEXT_MUTED))
                        .child(if entry.summary.is_empty() {
                            entry.package.clone()
                        } else {
                            entry.summary.clone()
                        }),
                ),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .flex_shrink_0()
                .child(backend_tag(entry.backend))
                .when_some(entry.scope.as_ref(), |row, scope| {
                    row.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(color(TEXT_MUTED))
                            .child(tr(scope)),
                    )
                })
                .child(actions),
        )
}

/// Compact installed-app card with metadata below the name.
pub fn installed_card(
    id: impl Into<ElementId>,
    entry: &InstalledApp,
    icon_path: Option<PathBuf>,
    actions: impl IntoElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .v_flex()
        .w(px(300.))
        .min_h(px(160.))
        .gap_2()
        .p(px(14.))
        .rounded(px(12.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
        .hover(|style| style.bg(kelowa_ui::theme::card_hover_surface()))
        .child(
            div()
                .h_flex()
                .gap_3()
                .items_center()
                .child(kelowa_ui::app_icon(icon_path, &entry.name, 48.))
                .child(
                    div()
                        .v_flex()
                        .min_w(px(0.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color(TEXT))
                                .child(entry.name.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.5))
                                .text_color(color(TEXT_MUTED))
                                .child(if entry.summary.is_empty() {
                                    entry.package.clone()
                                } else {
                                    entry.summary.clone()
                                }),
                        ),
                ),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(backend_tag(entry.backend))
                .when_some(entry.scope.as_ref(), |row, scope| {
                    row.child(
                        div()
                            .text_size(px(10.5))
                            .text_color(color(TEXT_MUTED))
                            .child(tr(scope)),
                    )
                }),
        )
        .child(div().flex_1())
        .child(actions)
}

/// Section heading used inside pages.
pub fn section(
    title: impl Into<SharedString>,
    caption: Option<String>,
    action: Option<AnyElement>,
) -> Div {
    section_sized(title, caption, action, 14.)
}

pub fn discover_section(
    title: impl Into<SharedString>,
    caption: Option<String>,
    action: Option<AnyElement>,
) -> Div {
    section_sized(title, caption, action, 16.)
}

fn section_sized(
    title: impl Into<SharedString>,
    caption: Option<String>,
    action: Option<AnyElement>,
    title_size: f32,
) -> Div {
    div()
        .h_flex()
        .justify_between()
        .items_center()
        .flex_wrap()
        .w_full()
        .gap_4()
        .child(
            div()
                .v_flex()
                .min_w(px(0.))
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(title_size))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(color(TEXT))
                        .child(tr(title.into().as_ref())),
                )
                .when_some(caption, |this, caption| {
                    this.child(
                        div()
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(tr(&caption)),
                    )
                }),
        )
        .when_some(action, |this, action| this.child(action))
}

/// Custom switch with a real animated thumb. The animation is a short
/// duration-based transition; the value itself is the persisted setting.
pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(22.))
        .w(px(38.))
        .flex_shrink_0()
        .rounded_full()
        .bg(if checked {
            color(ACCENT)
        } else {
            alpha(0xFFFFFF, 0.14)
        })
        .p(px(2.))
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(if checked {
                    color(kelowa_ui::theme::ON_ACCENT)
                } else {
                    color(TEXT)
                })
                .when(checked, |this| this.ml(px(16.))),
        )
}

/// A labeled setting row.
pub fn setting_row(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .h_flex()
        .justify_between()
        .flex_wrap()
        .gap_6()
        .w_full()
        .py(px(12.))
        .child(
            div()
                .v_flex()
                .flex_1()
                .min_w(px(0.))
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(color(TEXT))
                        .child(tr(title.into().as_ref())),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(17.))
                        .text_color(color(TEXT_MUTED))
                        .child(tr(description.into().as_ref())),
                ),
        )
        .child(div().flex_shrink_0().child(control))
}

/// Selectable segment used for theme and density pickers.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(28.))
        .px(px(11.))
        .flex()
        .items_center()
        .rounded(px(7.))
        .text_size(px(12.))
        .cursor_pointer()
        .when(selected, |this| {
            this.bg(alpha(ACCENT, 0.16))
                .text_color(color(TEXT))
                .border_1()
                .border_color(alpha(ACCENT, 0.35))
        })
        .when(!selected, |this| {
            this.text_color(color(TEXT_MUTED))
                .hover(|style| style.bg(alpha(0xFFFFFF, 0.05)).text_color(color(TEXT)))
        })
        .on_click(on_click)
        .child(tr(label.into().as_ref()))
}

pub fn panel() -> Div {
    div()
        .v_flex()
        .w_full()
        .rounded(px(14.))
        .bg(kelowa_ui::theme::card_surface())
        .border_1()
        .border_color(kelowa_ui::theme::outline())
}

/// A loading row with a real spinner.
pub fn loading(label: impl Into<SharedString>) -> Div {
    let label = tr(label.into().as_ref());
    div()
        .h_flex()
        .gap_2()
        .py(px(18.))
        .text_size(px(12.))
        .text_color(color(TEXT_MUTED))
        .child(gpui_kit::component::spinner::Spinner::new())
        .child(label)
}

pub fn loading_cards(animate: bool) -> Div {
    div()
        .h_flex()
        .flex_wrap()
        .gap_3()
        .children((0..3).map(|index| {
            div()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_3()
                .w(px(CARD_WIDTH))
                .h(px(174.))
                .rounded(px(14.))
                .bg(kelowa_ui::theme::card_surface())
                .border_1()
                .border_color(kelowa_ui::theme::app_card_outline())
                .child(kelowa_ui::skeleton(52. + index as f32, 52., animate))
                .child(kelowa_ui::skeleton(112. + index as f32, 12., animate))
                .child(kelowa_ui::skeleton(76. + index as f32, 10., animate))
        }))
}
