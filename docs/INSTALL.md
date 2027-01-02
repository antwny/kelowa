# Instalación y actualizaciones nativas

[Português do Brasil](INSTALL.pt-BR.md)

## Instalador de usuario

```sh
curl -fsSL https://raw.githubusercontent.com/antwny/kelowa/main/install.sh | sh
```

El instalador solo admite Linux x86-64 por ahora. Usa HTTPS, descarga el release estable más reciente desde GitHub, compara el archivo con su SHA-256, rechaza rutas y enlaces inesperados dentro del tarball, comprueba las bibliotecas dinámicas con `ldd` y ejecuta `kelowa --version` antes de reemplazar el archivo. No necesita privilegios root. Si existe otra versión, la conserva en `kelowa.previous`.

El SHA-256 detecta una descarga incompleta o alterada durante el transporte. El archivo de suma viaja en el mismo release de GitHub y no es una firma criptográfica independiente del editor.

## Dependencias de ejecución

El binario release usa glibc y enlaza con `libxcb.so.1`, `libxkbcommon.so.0` y `libxkbcommon-x11.so.0`, además de las bibliotecas base de glibc y libgcc. El sistema necesita un compositor gráfico y una sesión Wayland o X11. Las funciones Vulkan y las capacidades del compositor pueden depender también del driver gráfico y de su loader Vulkan.

El workflow compila sobre Ubuntu 22.04 para evitar depender de bibliotecas más nuevas que las presentes en esa base. El instalador comprueba el enlazado del binario y detalla cualquier biblioteca ausente; el usuario puede instalar el paquete que provee el SONAME faltante desde los repositorios de su distribución.

## Actualizar y quitar

- `kelowa --version` imprime la versión instalada.
- `kelowa --update` instala la última versión estable después de comprobar el SHA-256, el formato ELF, la arquitectura, las dependencias y el arranque de la versión nueva.
- `kelowa --uninstall` quita el binario de usuario, su copia anterior, el lanzador, el icono y metainfo. Mantiene los ajustes, el catálogo, las descargas y la caché.

La actualización solo reemplaza una instalación ejecutable y escribible que pertenece al usuario dentro de su HOME. Para Flatpak o una instalación gestionada por DEB, RPM, AUR u otro gestor, se debe usar ese gestor. El reemplazo se hace con rename atómico en el mismo directorio; si el chequeo del binario nuevo falla, se restaura el anterior.

Los tags `vX.Y.Z` publican una versión estable y los tags con sufijo, como `-rc.1`, se marcan como pre-release. El endpoint `releases/latest` selecciona la última estable. El instalador nativo sigue dirigido a Linux x86-64; comprueba las bibliotecas disponibles antes de reemplazar una versión existente. Kelowa se distribuye mediante este comando en línea o el archivo tar.gz publicado con su suma SHA-256.
