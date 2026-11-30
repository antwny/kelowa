# Validación local

## Comprobaciones automatizadas

Entorno: Linux x86-64, Rust 1.95 y `Cargo.lock`. La versión local no incluye rustfmt ni Clippy, así que se usaron los paquetes del mismo toolchain desde un directorio temporal.

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo check --workspace --all-targets --locked`
- `cargo test --workspace --locked`, incluidos los doc-tests. Para encontrar LLVM en esta instalación se usó `LD_LIBRARY_PATH=/usr/lib/rustlib/x86_64-unknown-linux-gnu/lib`.
- `appstreamcli validate` y `desktop-file-validate` sobre los metadatos instalables.

Las pruebas incluyen respuestas HTTP locales para caché y límites de GitHub, migración desde SQLite v1, recuperación del historial interrumpido, búsqueda de subcadenas vía FTS y reemplazo del catálogo. Una prueba de SquashFS se omite si faltan `mksquashfs` y `unsquashfs`.

## Instalación local

Se instaló el perfil release en `~/.local`. Kelowa arrancó correctamente y migró el catálogo existente de SQLite v3 a v4: sus 3385 entradas se conservaron y el índice FTS contiene las mismas 3385. El archivo anterior a cada migración se guardó como `catalog.db.pre-v3.bak` y `catalog.db.pre-v4.bak` en el directorio de datos.

## Validación manual pendiente

La captura de ventana no funcionó desde esta sesión Wayland mediante X11. Hace falta revisar la presentación visual en Wayland y X11, comprobar opacidad y desenfoque con ventanas compactas y amplias, y ejecutar transacciones reales de instalación en las distribuciones objetivo. Las pruebas de paquetes privilegiadas deben realizarse en máquinas virtuales desechables.
