# Validación local

## Comprobaciones automatizadas

Entorno: Linux x86-64 (CachyOS, sesión COSMIC/Wayland) y `Cargo.lock`. La revisión local 0.5.0 ejecutó las comprobaciones disponibles en este equipo.

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo check --workspace --all-targets --locked`
- `cargo test --workspace --locked`, incluidos los doc-tests. Para encontrar LLVM en esta instalación se usó `LD_LIBRARY_PATH=/usr/lib/rustlib/x86_64-unknown-linux-gnu/lib`.
- `appstreamcli validate` y `desktop-file-validate` sobre los metadatos instalables.
- `npm ci`, `npm run build` y `npm run check:links` en `web/`.

Las pruebas incluyen respuestas HTTP locales para caché y límites de GitHub, migraciones SQLite, categorías exactas y reemplazo del catálogo, selección de familias de distro, recuperación del historial interrumpido y búsqueda FTS. Una prueba de SquashFS se omite si faltan `mksquashfs` y `unsquashfs`.

## Instalación local

La compilación release 0.4.1 se instala en `~/.local`. Tras cada instalación se comprueban `kelowa --version` y el SHA-256 frente a `target/release/kelowa`. La inspección visual de esta revisión sigue pendiente.

## Validación manual pendiente

La captura de ventana no funcionó desde esta sesión Wayland mediante X11. Hace falta revisar la presentación visual en Wayland y X11, comprobar opacidad y desenfoque con ventanas compactas y amplias, y ejecutar transacciones reales de instalación en las distribuciones objetivo. Las pruebas de paquetes privilegiadas deben realizarse en máquinas virtuales desechables; las pruebas unitarias de detección no sustituyen esas transacciones.

Matriz breve para la ronda visual y funcional:

| Escenario | Comprobación |
| --- | --- |
| Ventana compacta y amplia, escalas 100/125/200 % | Navegación, texto legible, tarjetas sin desbordamiento |
| Temas claro y oscuro | Contraste de texto pequeño, foco visible, opacidad y desenfoque |
| Solo teclado | Acceso a pestañas, búsqueda, detalles, acciones y cierre de diálogos |
| Catálogo vacío y red desconectada | Error visible, datos previos conservados y reintento |
| Flatpak en usuario y sistema con el mismo ID | Dos filas distintas; abrir, actualizar y quitar el ámbito elegido |
| Cancelación y autorización denegada | Estado e historial correctos, sin operación atascada |
| AppImage nueva y reemplazo fallido | Ningún lanzador roto; versión previa recuperada |
