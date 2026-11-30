# Arquitectura y compatibilidad

El ejecutable kelowa-app contiene la vista raíz GPUI y Services. Las páginas envían solicitudes al servicio. Tokio ejecuta los adaptadores de kelowa-backends, el catálogo usa AppStream y kelowa-database mantiene SQLite. kelowa-core define identificadores, preferencias y eventos. kelowa-desktop se ocupa de XDG y de las capacidades de la ventana. El directorio hermano app es otro proyecto.

Las respuestas de búsquedas y detalles de GitHub llevan una generación de navegación para descartar resultados obsoletos. El cliente comparte solicitudes concurrentes por URL y guarda respuestas acotadas con ETag en el directorio de caché; las consultas de búsqueda vencen antes que los metadatos. Al recibir una respuesta de cuota, el cliente conserva un periodo de espera en memoria y respeta `Retry-After` o el tiempo de reinicio publicado.

Discover consulta la colección compacta de tendencias de Flathub y la página pública de tendencias semanales de GitHub. Cada respuesta se guarda aparte de la base SQLite y se puede volver a generar: Flathub se renueva cada doce horas; GitHub cada seis horas, con respaldo en una respuesta reciente. La sección semanal de GitHub evita el Search API para no consumir su cuota más limitada. Las cifras se muestran con su fuente y periodo: instalaciones del último mes para Flathub y estrellas ganadas esta semana para GitHub.

Discover también importa el JSON de AppImage Vault como una instantánea de metadatos, no como un servicio API. El archivo se valida y se cachea por 24 horas; ante un error de red se conserva la última copia válida. Los enlaces de assets se restringen al repositorio GitHub declarado. La descarga del binario ocurre solo al instalar, y usa SHA-256 cuando el catálogo lo publica. Como el upstream no publica aún su lista mediante un feed automático estable, la instantánea puede envejecer; `KELOWA_APPIMAGE_CATALOG_URL` permite apuntar a un feed HTTPS mantenido.

SQLite mantiene una conexión serializada, con WAL en bases de disco. El esquema v4 contiene índices y disparadores para FTS5 trigram; consultas de tres o más caracteres usan búsqueda indexada y validan las coincidencias para mantener semántica de subcadena. Consultas cortas usan `LIKE`. Migraciones incrementales añaden índices, FTS y propiedad del proceso para descargas activas. El catálogo y los resultados de búsqueda siguen siendo memoria por petición; la caché HTTP es una copia reemplazable, no una fuente de verdad.

El canal de eventos está acotado. Eventos de progreso frecuentes se limitan en frecuencia y se pueden descartar si el consumidor queda atrás; eventos de cambio de etapa y resultado se envían como eventos ordinarios. Los datos de progreso deben seguir siendo informativos: el estado persistido de una operación se actualiza antes de informar su resultado final.

Se conserva el conjunto compatible de Cargo.lock con gpui-kit 0.10.0 y gpui-pre 0.3.12. Mezclar tipos de la distribución gpui 0.2.2 con los reexportados por el kit rompe la identidad de tipos de Rust. La fuente exacta de las interfaces Window, SliderState y de los backends de compositor está en los paquetes resueltos por Cargo.

La opacidad de todos los píxeles requiere una operación del compositor. Para X11 se comprueban el propietario de la selección de composición y el anuncio de la propiedad de opacidad por el gestor. Wayland conserva el 100 %. GPUI puede enviar una petición de desenfoque Wayland. El protocolo KDE anuncia el efecto mediante un global específico. La disponibilidad puede cambiar al reiniciar el compositor. Los efectos sin detección fiable permanecen deshabilitados. Windows requiere pruebas y un adaptador específico.

Referencias: [GPUI](https://github.com/zed-industries/zed/tree/main/crates/gpui), [GPUI Kit](https://github.com/longbridge/gpui-kit), [AppStream](https://www.freedesktop.org/software/appstream/docs/), [Komi Store](https://github.com/komi-store/komi-store), [Desktop Entry](https://specifications.freedesktop.org/desktop-entry-spec/latest/).

Komi Store publica su código bajo Apache-2.0. Se consultaron su descubrimiento de proyectos y su navegador de lanzamientos como referencia funcional. Kelowa conserva su propia interfaz, código e icono. [Proyecto de referencia](https://github.com/komi-store/komi-store)

La API de GitHub permite consultar lanzamientos públicos de forma anónima. La selección de assets pasa por el servicio de aplicación y la inspección del formato ocurre en el adaptador. [API de lanzamientos](https://docs.github.com/en/rest/releases/releases)

La especificación ext-background-effect-v1 requiere comprobar la capacidad de desenfoque anunciada por el gestor. La implementación consulta ese evento en una conexión de trabajo y GPUI configura la superficie de la ventana en su propia conexión. [Protocolo Wayland](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/blob/main/staging/ext-background-effect/ext-background-effect-v1.xml)
