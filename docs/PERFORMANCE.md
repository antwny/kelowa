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

## Revisión 0.6.0 — 2026-12-19

Con el mismo equipo y una copia local de la caché Flathub de 3384 aplicaciones,
cinco ejecuciones de `target/release/examples/measure_catalog` dieron
`297, 297, 298, 298, 302` ms. Mediana: **298 ms**; p95 por rango más próximo:
**302 ms**. El mayor `VmHWM` observado fue **14 020 KiB**. La entrada y la
versión del compilador difieren de la medición anterior; estos valores no
demuestran una mejora porcentual.

La comprobación de releases de AppImages instaladas limita las solicitudes
concurrentes a seis y utiliza la caché HTTP con ETag. La apertura de una
colección completa ahora contrasta los identificadores de Flathub mediante un
conjunto en memoria, evitando una búsqueda lineal por cada AppImage. Faltan
mediciones reproducibles de arranque, desplazamiento GPUI y memoria de la
aplicación completa en diferentes tamaños de catálogo; deben registrarse en
una sesión gráfica para establecer un umbral de regresión.
