# Validación de Kelowa 0.6.0

## Comprobaciones automatizadas

Entorno local: Linux x86-64, sesión COSMIC/Wayland y dependencias fijadas en `Cargo.lock`.

- `cargo fmt --all --check`
- `cargo check --workspace --all-targets --locked`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --workspace --locked`, incluidos los doc-tests. La prueba de rollback del actualizador comprueba que la versión restaurada conserva permisos ejecutables.
- `appstreamcli validate` y `desktop-file-validate` sobre los metadatos instalables.
- `npm run build` y `npm run check:links` en `web/`.
- Compilación release, comprobación de `kelowa --version`, empaquetado tar.gz, SHA-256 y `packaging/check-updater-compat.sh`.

La prueba de integración SquashFS se ejecuta en CI con `squashfs-tools`. En este equipo faltan `mksquashfs` y `unsquashfs`; la prueba está marcada como opcional y no representa una regresión de código.

## Validación manual de interfaz y operaciones

La prueba breve de arranque confirma que la aplicación permanece en ejecución. Esta sesión no dispone de una herramienta de captura de Wayland, por lo que la comprobación visual detallada y las transacciones privilegiadas requieren una sesión gráfica interactiva y máquinas de prueba. La matriz para esa ronda es:

| Escenario | Comprobación |
| --- | --- |
| 1366 × 768, ventana compacta y amplia; escalas 100/125/200 % | Banner, tarjetas completas, categorías y navegación horizontal |
| Temas claro, oscuro y personalizado | Contraste, foco, transparencia, opacidad y desenfoque |
| Solo teclado | Pestañas, búsqueda, carruseles, detalles, acciones y diálogos |
| Catálogos vacíos, parciales y red desconectada | Mensajes neutros, datos previos y reintento |
| Flatpak usuario/sistema con el mismo ID | Filas y acciones de actualización independientes |
| Cancelación del actualizador | Descarga interrumpida sin reemplazar el ejecutable |
| Reemplazo fallido de Kelowa y AppImage | Versión previa ejecutable y lanzadores intactos |
| APT, Pacman, DNF, Zypper y Flatpak | Transacciones reales en máquinas desechables de cada familia |

La documentación de rendimiento separa la medición reproducible del parser de la validación de desplazamiento y memoria de la aplicación completa.
