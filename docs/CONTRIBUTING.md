# Desarrollo

Compila desde el directorio que contiene el Cargo.toml del workspace. Los cambios de interfaz pertenecen a kelowa-ui y kelowa-app. Añade adaptadores de distribución en kelowa-backends e implementa NativeBackend para conectarlos a búsqueda, inventario y cambios de paquetes.

Ejecuta cargo fmt --all --check, cargo check --workspace --locked, cargo clippy --workspace --all-targets --locked -- -D warnings y cargo test --workspace --locked.

Usa archivos temporales y perfiles XDG aislados para las pruebas. Para probar el importador con metadatos ya instalados, define KELOWA_TEST_APPSTREAM con la ruta absoluta al archivo appstream.xml.gz y ejecuta cargo test -p kelowa-app --test catalog -- --nocapture. Las pruebas de instalación privilegiada requieren una máquina virtual desechable.
