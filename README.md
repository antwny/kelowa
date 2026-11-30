# Kelowa Store

![Kelowa](docs/kelowa.svg)

**Kelowa** — Your apps. Your Linux. Your choice.

Tienda de aplicaciones de escritorio para Linux, escrita en Rust y GPUI. El catálogo y el inventario se guardan en SQLite. Las preferencias se guardan en el directorio de configuración XDG del usuario.

## Ejecutar desde el código fuente

Se ha compilado con Rust 1.95 en Linux x86-64. El proyecto fija GPUI Kit 0.10.0 y las dependencias transitivas en Cargo.lock. El backend gráfico necesita una sesión Wayland o X11 y Vulkan. El enlazado en Linux necesita las bibliotecas de XCB y xkbcommon.

```sh
cargo run --locked -p kelowa-app
```

## Instalar y actualizar

El instalador de usuario descarga el último release estable publicado en GitHub, comprueba el SHA-256 del archivo y lo instala en `~/.local/bin`, sin `sudo`. El primer release, `v0.1.0`, es una publicación pública de prueba para validar la instalación y el uso en equipos Linux x86-64:

```sh
curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh
```

También puedes ejecutar `kelowa --version`, `kelowa --update` o `kelowa --uninstall`. La actualización conserva la versión anterior como `~/.local/bin/kelowa.previous`; si la comprobación posterior falla, restaura el ejecutable anterior. La opción de actualización dentro de Acerca de usa el mismo flujo. `--uninstall` quita el ejecutable y los accesos directos, pero conserva ajustes, catálogo, descargas y caché.

Los releases estables se crean con un tag `vX.Y.Z` que coincide con la versión del workspace en `Cargo.toml`. La publicación adjunta el binario Linux x86-64, el icono, los metadatos del escritorio y el SHA-256 del archivo. El workflow de release espera a que finalice correctamente el workflow de calidad antes de compilar y publicar.

El instalador nativo requiere Linux x86-64 con glibc, una sesión gráfica Wayland o X11, Vulkan y las bibliotecas XCB y xkbcommon. El workflow comprueba el enlazado en contenedores de Arch, Ubuntu y Fedora; esto no sustituye la validación de ventanas y efectos gráficos en escritorios reales. Consulta [Instalación y actualizaciones](docs/INSTALL.md) antes de probarlo en otra distribución.

## Funciones disponibles

- Ocho destinos de navegación, barra lateral plegable y ajustable entre 176 y 380 píxeles, búsqueda global con retardo en Flatpak, GitHub y repositorios del sistema, modo claro, oscuro y del sistema, acento, densidad y preferencias de apariencia persistentes.
- Efectos de ventana según el compositor. La opacidad afecta al fondo y a las superficies sin desvanecer texto ni iconos. X11 solicita el desenfoque compatible; Wayland lo detecta mediante el protocolo KDE o ext-background-effect-v1.
- Importación de AppStream, categoría, búsqueda, iconos locales y selección de un remoto Flatpak con metadatos disponibles. Para un primer arranque sin red se puede usar el catálogo que Flatpak ya importó.
- Discover combina catálogo reciente con tendencias de Flathub (instalaciones del último mes) y proyectos de GitHub (estrellas ganadas esta semana). Ambos feeds se almacenan en caché para que abrir la tienda no repita las consultas.
- Discover incluye estantes de AppImages populares y actualizadas recientemente, con iconos, capturas, metadatos y páginas de detalle integradas. El catálogo inicial usa la instantánea pública incluida por AppImage Vault; no es una API viva y su frescura depende de que ese proyecto publique una lista nueva. Kelowa la guarda en caché durante 24 horas y conserva la copia válida si falla la red. `KELOWA_APPIMAGE_CATALOG_URL` permite configurar otro feed HTTPS.
- Búsqueda e inventario de paquetes APT, Pacman, DNF y Zypper mediante adaptadores independientes. La sección AUR permite buscar explícitamente y abrir los archivos de compilación.
- GitHub Releases permite buscar repositorios públicos, consultar hasta cien lanzamientos y elegir un asset. La aplicación puede instalar AppImages tipo 2 y paquetes DEB, RPM y Flatpak locales compatibles con el equipo. Los formatos sin instalador compatible se guardan como descargas. Las respuestas públicas de GitHub se conservan temporalmente en caché para reducir solicitudes.
- Integración XDG de AppImages, registro de la versión del lanzamiento y del origen de la descarga. El centro de actualizaciones integra Flatpak, APT y actualizaciones completas mediante Pacman, DNF y Zypper.

## Empaquetado

```sh
make build
packaging/build-deb.sh
```

El archivo DEB aparece en target/packages. Para preparar un árbol de instalación de otro paquete, ejecuta make install con DESTDIR y PREFIX. El Makefile instala el binario, el lanzador, el icono, los metadatos AppStream y la licencia. El script DEB también acepta como argumento la ruta a un binario nativo ya compilado.

## Estado de entrega

`v0.1.0` es un primer release de prueba, enfocado en validar la instalación de una línea y el comportamiento de la aplicación en equipos Linux x86-64. Antes de recomendarlo ampliamente, faltan pruebas de interfaz en compositores y escritorios reales, transacciones de instalación en máquinas aisladas por distribución, revisión de firmas de editores, actualizaciones gestionadas de AppImages, una cola reanudable de descargas, validación de actualizaciones nativas, comprobaciones de accesibilidad visual y publicación mantenida para Flathub, AppImage, RPM y Arch/AUR. Windows requiere un motor de instalación y pruebas propios. La popularidad y las recomendaciones requieren fuentes verificables. El historial registra por separado las fases de descarga e instalación; una operación interrumpida al cerrar Kelowa se marca como fallida al volver a abrirla.

[Arquitectura](docs/ARCHITECTURE.md) · [Seguridad](docs/SECURITY.md) · [Pruebas y contribuciones](docs/CONTRIBUTING.md) · [Licencias de dependencias](docs/DEPENDENCIES.md)

## Otras recetas de distribución

- Ejecuta packaging/source-archive.sh para crear el tarball, el PKGBUILD con su SHA-256 y el spec RPM en target/packages. El tarball local es la fuente de ambas recetas. Una publicación en AUR requiere alojar esa fuente y actualizar su URL.
- packaging/build-appimage.sh prepara un AppDir e invoca appimagetool. La portabilidad del binario depende de las bibliotecas gráficas y de la versión de glibc del destino.
- packaging/flatpak/prepare.sh prepara el manifiesto y las dependencias para un build local con flatpak-builder, la SDK Freedesktop 25.08 y su extensión Rust. El manifiesto está orientado al catálogo y a las descargas dentro del sandbox. La gestión de paquetes del anfitrión desde Flatpak requiere un servicio D-Bus con permisos acotados. La publicación en Flathub necesita una URL pública del proyecto, fuentes descargables y una revisión de los metadatos.
