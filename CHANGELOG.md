# Changelog

## 0.7.0 — 2027-01-01

- Adiciona interface em português do Brasil, detecção de localidade pt-BR, instalador e site traduzidos.
- Adiciona tradução opcional das descrições públicas do catálogo com cache local por idioma e preservação do nome original dos aplicativos. A tradução automática vem desativada por padrão e pode ser ativada nas configurações; também é possível traduzir manualmente cada descrição.
- Adiciona documentação web em espanhol e português do Brasil, além de uma seção de colaboradores no Sobre.
- Adiciona conversão experimental local de pacotes DEB/RPM em AppImage, com runtime AppImage verificado, fallback de bibliotecas do Homebrew e proteções de extração e permissões.
- Melhora a compatibilidade com hosts image-managed Bluefin e GNOME OS e respeita `XDG_DATA_DIRS`.

## 0.6.0 — 2026-12-19

- Refina o banner em destaque, seleção de capturas, atalhos de categoria, cartões de coleção e navegação em carrossel.
- Adiciona navegação completa pelas coleções e reorganiza Fontes em torno de gerenciadores e catálogos disponíveis.
- Melhora Instalados, Atualizações, seleção por atualização e histórico de downloads.
- Preserva permissões executáveis ao restaurar uma autoatualização com falha e permite cancelar durante o download.
- Usa cores semânticas de superfície na navegação e nos controles de busca em temas claros e personalizados.

## 0.5.0 — 2026-12-09

- Refine navigation, header spacing, featured banner and app cards across light and dark themes.
- Add an Installed grid with incremental loading and clearer app actions and icons.
- Improve search loading and context, update freshness and package manager detection.
- Correct GitHub release installation names and optimize catalog category queries.

## 0.4.1 — 2026-12-06

- Cancela el grupo de procesos completo de una operación (pkexec y el gestor de paquetes) y espera a que termine, en lugar de dejar el comando privilegiado huérfano.
- Cierra de forma ordenada ante SIGTERM, SIGHUP o SIGINT (cierre de sesión, apagado, Ctrl+C): cancela la transacción activa y espera antes de salir.
- Pide confirmación antes de cancelar mientras el gestor de paquetes trabaja y amplía el límite de `pacman -Syu` a una hora.
- Deja de matar procesos al superar el límite de salida: solo deja de reenviar texto para no interrumpir transacciones largas.
- Avisa al arrancar si la preparación de Flathub se interrumpió y sugiere el comando de reparación según la distribución.
- Traduce los mensajes de operaciones interrumpidas y el aviso de Polkit no disponible.
- «Cerrar al terminar» espera a que se vacíe la cola de operaciones y mantiene la ventana abierta si algo falla.
- Ajusta la barra lateral y mejora el tamaño y la ubicación de sus iconos.
- Corrige el paquete de actualización para que Kelowa 0.3.0 pueda instalar esta versión directamente.
- Mantiene visible el aviso de actualización y muestra el error cuando falla la instalación.

## 0.4.0 — 2026-12-04

- Distingue operaciones e instalaciones por paquete, origen y ámbito Flatpak.
- Recupera el binario AppImage anterior si falla la publicación de su lanzador.
- Acota las salidas de procesos, respuestas de imágenes y catálogo AppStream.
- Muestra errores de búsqueda y categorías; descarta respuestas de navegación antiguas.
- Consulta actualizaciones por fuente en paralelo y permite actualizar paquetes DNF y Zypper por separado.
- Retira la ruta experimental de instalación AUR; la búsqueda AUR sigue siendo de consulta.
- Añade un índice para recuperar descargas locales sin recorrer el historial completo.

## 0.3.0 — 2026-12-03

- Permite elegir un color de acento personalizado y lo aplica a la interfaz.
- Evita que nombres largos de paquetes desborden las tarjetas y confirmaciones de instalación.
- Añade cola, seguimiento e historial de operaciones, con opción para retirar o reintentar acciones.
- Facilita preparar Flatpak y Flathub para el usuario cuando todavía no están configurados.
- Publica el nuevo sitio de Kelowa en GitHub Pages.

## 0.2.0 — 2026-11-30

- Añade una vitrina editorial dinámica para las destacadas de Flathub, con diversidad de categorías e historial local de exposición.
- Mejora la presentación de screenshots con validación de dimensiones, selección por calidad y fallback visual durante carga o error.
- Extrae y cachea paletas desde los iconos, con composiciones adaptadas al tema y etiquetas de categorías en español.
- Refuerza el instalador/actualizador nativo, el cierre de la aplicación y la gestión de idioma.

## 0.1.0 — 2026-11-29

- Primera versión estable para Linux x86-64.
