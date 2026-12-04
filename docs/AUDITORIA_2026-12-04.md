# Auditoría técnica de Kelowa — 2026-12-04

## Avance de la versión 0.4.0

Se aplicaron las correcciones de identidad de operaciones e instalaciones,
recuperación del binario y el icono AppImage, límites de captura de procesos y respuestas
de imágenes, límites del XML AppStream, lectura indexada del historial,
tratamiento de errores de catálogo y navegación, consultas de actualización
en paralelo y operaciones individuales DNF/Zypper. Los coordinadores de
operaciones y de refresco se separaron en módulos propios. La ruta AUR que ejecutaba
`makepkg` se retiró; AUR permanece para consulta. CI incorpora la construcción
de Astro y la prueba de SquashFS. Las pruebas Rust, `cargo fmt`, la construcción
Astro y la validación AppStream pasaron tras estos cambios.

Siguen pendientes los medios reales y una validación visual en la sesión del
usuario, mediciones de extremo a extremo de UI y SQLite,
así como la separación restante de controladores y páginas. Los hallazgos de
abajo describen el estado auditado antes de aplicar esta versión.
La importación AppStream ya tiene una medición local reproducible en
[`PERFORMANCE.md`](PERFORMANCE.md).

## Alcance y método

Se revisó el estado **actual del árbol de trabajo**, que contiene cambios sin confirmar: siete crates Rust, la aplicación GPUI, los backends de paquetes, SQLite, el catálogo, la integración de escritorio, el instalador, el actualizador, el sitio Astro y los flujos de CI. Se leyeron los flujos principales y los puntos de entrada, salida, estado y errores. Esta es una auditoría estática complementada con pruebas; no se ejecutaron transacciones privilegiadas ni una inspección visual en compositor.

Verificación local: `cargo test --workspace --locked` pasó (80 pruebas; una prueba de SquashFS quedó omitida porque requiere herramientas externas). `cargo fmt --all --check` pasó. Clippy no pudo ejecutarse porque falta el componente `cargo-clippy` del toolchain local. La compilación web no pudo ejecutarse porque `npm` no está instalado. La suite Rust emite cuatro avisos de dependencias no usadas en los manifiestos de catalog, desktop y ui.

## Lectura global

La separación entre dominio, catálogo, backends, base de datos, integración de escritorio y UI es razonable. Hay controles útiles: argumentos separados para comandos, autorización por `pkexec`, descargas HTTPS, límites y hashes en binarios, caché de GitHub con ETag, generación para resultados de búsqueda, transacciones SQLite y cola serial para operaciones. La documentación reconoce límites reales de compatibilidad y pruebas manuales pendientes.

El riesgo principal está en los límites entre módulos: una etiqueta visible se usa como identidad de operación, varias fuentes se funden por `app_id`, algunas tareas convierten fallos en listas vacías y una instalación AppImage actualiza dos recursos sin transacción. En rendimiento, el trabajo de red y parsing está fuera del hilo UI, pero hay lecturas sin límite previo y refrescos secuenciales. En UI/UX, la aplicación tiene estados de carga y progreso, pero la web todavía muestra marcadores de posición para todos los medios del producto.

## Hallazgos priorizados

### P0 — Corregir antes de confiar en operaciones de instalación

1. **La identidad de una operación depende del nombre mostrado.** `start_operation` considera duplicadas dos tareas con la misma `label` (`services.rs:1548-1563`). Instalar dos paquetes llamados igual desde fuentes distintas puede devolver el ID de la primera tarea y omitir la segunda; `update_all` usa además una etiqueta común para todos los gestores nativos (`services.rs:1930-1945`). La UI también identifica instalaciones por `Installing {entry.name}` (`pages.rs:80-90`). Introducir una clave estructurada `(acción, backend, paquete/origen)` separada de la etiqueta, y probar nombres iguales entre fuentes y dos gestores nativos.

2. **AppImage deja estado parcial si falla el último paso.** Se escribe la entrada `.desktop` antes del `rename` del binario (`appimage.rs:283-298`). Si el movimiento falla, una instalación nueva deja un lanzador roto; al reemplazar una existente, el lanzador puede describir una versión que nunca se instaló. Preparar binario, icono y entrada en rutas temporales; publicar en un orden recuperable, conservar respaldo y restaurar el estado anterior ante error. Añadir prueba de fallo de `rename`.

### P1 — Fiabilidad y recursos

4. **Un fallo de la tarea de escritura del catálogo puede marcarlo como actualizado.** Tras `spawn_blocking`, solo se trata `Ok(Err(...))`; un `JoinError` pasa al sello de tiempo (`services.rs:733-743`). Gestionar las tres ramas de `Result<Result<...>, JoinError>`, actualizar metadatos únicamente después de escritura confirmada y probar una tarea fallida.

5. **Las respuestas de imágenes se cargan enteras antes de aplicar el límite.** Iconos y capturas llaman a `read_to_vec()` y comprueban el tamaño después (`icons.rs:48-60`, `icons.rs:95-108`). Un servidor que emita datos continuos puede consumir mucha memoria. Aplicar límite en el lector de red antes de asignar, validar dimensiones y complejidad de imagen, y limitar la concurrencia de descargas.

6. **La salida de ciertos procesos se limita demasiado tarde.** `CommandSpec::output` usa `wait_with_output()` y comprueba `MAX_CAPTURE_BYTES` cuando el proceso ya terminó (`runner.rs:176-203`). Sustituirlo por lectura incremental con tope por flujo y cancelación del proceso al superar el límite. Probar una salida mayor al límite sin crecimiento proporcional de memoria.

7. **La identidad de aplicaciones instaladas pierde el origen.** `collect_installed` indexa por `app_id` (`services.rs:785-827`); dos instalaciones Flatpak de usuario/sistema o una entrada nativa y Flatpak con el mismo ID se colapsan. `docs/SECURITY.md` ya advierte parte del problema. Usar identidad compuesta con fuente, ámbito e ID; reflejar el ámbito en abrir, quitar y actualizar.

8. **Los fallos de lectura se convierten en estados vacíos.** Búsqueda y categorías usan `unwrap_or_default()` ante errores de SQLite o de tarea (`services.rs:1034-1069`); `refresh_state` ignora errores de persistencia (`services.rs:776-783`). El usuario ve «sin resultados» o datos aparentemente actualizados. Enviar eventos de error por fuente, conservar datos previos y ofrecer reintento; registrar contexto técnico para diagnóstico.

9. **Las consultas de actualizaciones se encadenan.** `collect_updates` espera Flatpak y luego cada backend nativo en serie (`services.rs:832-866`). Un gestor lento retrasa la pantalla completa. Ejecutar consultas independientes en paralelo con límite y timeout por fuente; publicar resultados parciales y fecha del último refresco válido. No ejecutar gestores que no correspondan a la distribución detectada.

10. **La carga del catálogo y el historial no tienen presupuesto claro de memoria.** AppStream acepta hasta 64 MiB comprimidos y `parse_flathub` acumula todas las entradas (`flathub.rs:219-255`); luego se serializan otra vez en SQLite (`database/src/lib.rs:225-263`). La instalación local busca un registro leyendo todo el historial (`services.rs:2076-2081`). Añadir límite del XML descomprimido y número/tamaño de entradas; consultar el historial por ruta con índice SQL. Medir pico de RSS y tiempo de importación con catálogo real.

### P2 — Experiencia, arquitectura y mantenimiento

11. **La web pública carece de los medios definidos.** `web/src/config/media.ts` define nueve capturas y un vídeo, pero `web/public/media` contiene solo README. `MediaFrame.astro:21-30` comprueba si existen y muestra marcadores de posición. Generar medios reales o reemplazar esas secciones por contenido final; añadir un gate de build que falle si falta un medio requerido.

12. **La navegación de categorías conserva solo el nombre, no una generación de solicitud.** `AppEvent::Category` incluye `name` y `entries` (`services.rs:183`, `services.rs:1034-1044`); la UI acepta cualquier respuesta cuyo nombre coincida con la categoría actual (`app.rs:1092-1100`). En una secuencia A→B→A puede aparecer una respuesta antigua de A. Añadir generación como en Search y conservar el estado de carga hasta la respuesta vigente.

13. **La capacidad de actualización por elemento es desigual.** `update_item` solo implementa Flatpak y APT (`services.rs:1892-1923`), aunque los backends nativos detectan actualizaciones. La acción por fuente puede actualizar todo el sistema. Explicar el alcance en la UI y añadir operación individual por backend donde el gestor la permita; probar escenarios con actualizaciones mixtas.

14. **La UI concentra demasiado estado y renderizado.** `app.rs` tiene ~3900 líneas, `pages.rs` ~4500 y `services.rs` ~2600. Esto complica aislar efectos, probar transiciones y localizar regresiones. Extraer controladores por flujo (búsqueda, catálogo, operaciones, detalle) y componentes de página con estado explícito. Mantener `Services` como coordinador fino y contratos de eventos tipados.

15. **Hay dependencias y gates incompletos.** `cargo test` avisa de dependencias no usadas; el workflow de calidad valida Rust y metadatos de escritorio, pero no construye `web` (`.github/workflows/quality.yml`). Quitar dependencias sobrantes, ejecutar build Astro y añadir un chequeo estático de enlaces/medios. La prueba SquashFS omitida debe correr en CI con `mksquashfs` y `unsquashfs`.

16. **Falta validación visual reproducible.** `docs/UX_AUDIT.md` y `docs/VALIDATION.md` dejan pendientes Wayland, X11, opacidad, tamaños y transacciones en distribuciones objetivo. Crear matriz manual corta de tareas reales y capturas de referencia: ventana compacta/ancha, teclado, escala 125/200 %, tema claro/oscuro, pantalla vacía, red caída, autorización denegada y cancelación. Incorporar contraste y tamaño de texto pequeño a los criterios de aceptación.

17. **La implementación AUR contiene una ruta de instalación sin integrar.** La aplicación solo llama a `AurBackend::search` (`services.rs:1258-1267`); `fetch_pkgbuild` e `install` no tienen llamadores en la UI. El comentario inicial de `aur.rs` dice que el módulo no ejecuta `makepkg`, pero `install` sí lo hace (`aur.rs:133-182`). Si se conecta esa ruta, la revisión HTTP del `PKGBUILD` y el posterior `git clone --depth=1` de HEAD no garantizan el mismo contenido. Aclarar en producto que AUR es solo descubrimiento; si se habilita instalar, fijar un commit, presentar el árbol completo para aprobación y verificarlo antes de ejecutar `makepkg`.

## Plan de mejoras

| Fase | Trabajo | Resultado verificable |
| --- | --- | --- |
| 1. Integridad | Identidad estructurada de operaciones y publicación AppImage recuperable | Pruebas de nombres duplicados y fallo de publicación; ninguna operación se omite ni deja lanzador roto |
| 2. Fiabilidad | Manejo de `JoinError`, errores visibles por fuente, lecturas de red/proceso acotadas | Pruebas con tarea fallida, servidor de respuesta infinita y comando verboso; estado anterior conservado y memoria acotada |
| 3. Escala | Claves compuestas de instalaciones, refrescos paralelos acotados, límites AppStream, consulta SQL de historial | Casos usuario/sistema y fuentes duplicadas correctos; mediciones de arranque, búsqueda y pico RSS antes/después |
| 4. Producto | Medios reales del sitio, acciones de actualización coherentes, claridad sobre AUR, mejoras de teclado y texto | Build web pasa con medios, matriz visual y funcional completada en Wayland/X11; AUR no promete instalación no disponible |
| 5. Mantenimiento | Separar flujos de `app.rs`/`pages.rs`/`services.rs`, limpiar dependencias y ampliar CI | Módulos con pruebas de transición, web y SquashFS en CI, sin avisos de dependencias |

## Métricas iniciales propuestas

Medir antes de optimizar con un catálogo real y hardware declarado: tiempo hasta ventana interactiva, tiempo hasta primer resultado local/remoto, duración de refresco por fuente, pico de RSS al importar AppStream, coste de búsqueda de 2 y 5 caracteres, tiempo para 1/10/100 iconos, y comportamiento bajo red lenta o sin red. Registrar p50/p95 de operaciones de UI y fallos por etapa, sin incluir rutas personales o tokens. Estas métricas aún no se midieron; cualquier promesa de mejora cuantitativa sería prematura.

## Casos límite para la siguiente ronda de pruebas

- Dos apps con el mismo nombre desde orígenes distintos; dos remotos Flatpak; instalaciones de usuario y sistema con el mismo ID.
- Cierre durante descarga, instalación, reemplazo AppImage y actualización propia; reanudación y limpieza posterior.
- Disco lleno, destino sin permisos, archivo local cambiado tras confirmación, symlink y ruta con espacios o Unicode.
- Respuesta HTTP sin `Content-Length`, truncada, enorme, lenta, con redirección y con checksum erróneo.
- Cancelación mientras `pkexec`, `apt`, `pacman`, `flatpak` o `makepkg` espera o genera salida continua.
- Catálogo vacío/corrupto, XML comprimido pequeño que se expande mucho, caché obsoleta y cambio rápido de categoría/búsqueda.
- Teclado completo, lector de pantalla, escala fraccionaria, ventana estrecha, compositor sin desenfoque y lenguaje español.

## Límites de la auditoría

No se evaluó rendimiento con profiler, Lighthouse o datos de producción; los hallazgos de rendimiento son riesgos inferidos de rutas concretas. No se ejecutaron instalaciones reales, pruebas en máquinas virtuales ni capturas de GPUI. El sitio Astro no se compiló localmente por falta de `npm`; Clippy tampoco por falta del componente local. La revisión se basa en los archivos modificados existentes y puede cambiar si se confirman versiones distintas.
