# Operaciones de paquetes

La aplicación comprueba el UID efectivo al arrancar. Los adaptadores nativos pasan argumentos individuales al gestor mediante pkexec. Flatpak gestiona su propia autorización. La interfaz solicita confirmación para eliminar una aplicación y para descargar o instalar un asset de GitHub. En Arch la instalación de paquetes oficiales incluye la actualización completa del sistema.

La descarga usa HTTPS y calcula SHA-256 mientras recibe los bytes. Cuando la API de GitHub devuelve un digest SHA-256, una discrepancia cancela la instalación. Un digest publicado por el mismo origen permite comprobar los bytes recibidos. La autenticación del editor mediante firmas independientes sigue pendiente.

La integración de AppImage admite ELF64 tipo 2 para x86-64 y AArch64, con SquashFS o DwarFS 2.3–2.5. Comprueba la cabecera ELF, la arquitectura y la estructura del sistema de archivos integrado sin ejecutar el AppImage. Extrae el nombre, las categorías y el icono propio con límites para el número de entradas y el tamaño de los archivos seleccionados. Si la lectura directa de SquashFS falla, intenta `unsquashfs` cuando está disponible; el icono del catálogo o de GitHub es el último recurso. El programa queda en un directorio privado de Kelowa dentro de XDG_DATA_HOME. La reinstalación reemplaza únicamente una entrada de escritorio marcada como gestionada por Kelowa. La ejecución solicitada por el usuario activa el modo de extracción del runtime de AppImage para reducir la dependencia de FUSE.

Los archivos abiertos desde el gestor de archivos o desde Descargas se revisan y confirman antes de instalarse. Kelowa conserva el archivo original fuera de su directorio de descargas. Los paquetes Flatpak, DEB, RPM y Pacman se entregan a sus gestores respectivos; los AppImages se copian al directorio gestionado. Una segunda invocación de Kelowa envía la ruta a la ventana ya abierta mediante un socket Unix accesible solo al usuario.

Los paquetes DEB pueden ejecutar scripts de mantenimiento con privilegios. Se consulta la arquitectura del paquete antes de entregarlo a APT. La revisión AUR de la interfaz abre el árbol de archivos publicado por la comunidad. Un flujo de compilación AUR debe fijar y verificar la revisión exacta aprobada antes de ejecutarla.

La identidad del catálogo depende del identificador AppStream y del origen. Una entrada externa del launcher conserva la procedencia «Desktop entry» mientras no se haya determinado su propietario. Las instalaciones de Flatpak de usuario y sistema que comparten un ID requieren más trabajo de desambiguación.
