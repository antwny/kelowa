# Medición local de catálogo — 2026-12-04

Equipo: AMD Ryzen 5 4500U, 6 CPU lógicas, Linux x86-64. Compilación `--release`
con Rust 1.100.1. Entrada: caché AppStream local de Flathub del 2026-12-03,
11.4 MB comprimidos y 3382 aplicaciones válidas.

Comando reproducible:

```sh
cargo run --release --locked -p kelowa-catalog --example measure_catalog -- /ruta/appstream.xml.gz
```

Diez ejecuciones consecutivas, con caché de archivos caliente: tiempos en ms
`303, 298, 306, 300, 300, 294, 312, 298, 295, 305`. Mediana: **300 ms**;
p95 por rango más próximo: **312 ms**. Pico de memoria residente por proceso
(`VmHWM`): **13 748 KiB** como máximo.

Esta medición cubre descompresión y parsing hasta `Vec<AppEntry>`. No incluye
escritura SQLite, renderizado, red ni el consumo total de la aplicación. No hay
medición anterior comparable a 0.4.0, así que estos valores son una referencia
para detectar regresiones, no una mejora porcentual demostrada.
