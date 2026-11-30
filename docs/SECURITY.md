# Operaciones de paquetes

La aplicación comprueba el UID efectivo al arrancar. Los adaptadores nativos pasan argumentos individuales al gestor mediante pkexec. Flatpak gestiona su propia autorización. La interfaz solicita confirmación para eliminar una aplicación y para descargar o instalar un asset de GitHub. En Arch la instalación de paquetes oficiales incluye la actualización completa del sistema.

La descarga usa HTTPS y calcula SHA-256 mientras recibe los bytes. Cuando la API de GitHub devuelve un digest SHA-256, una discrepancia cancela la instalación. Un digest publicado por el mismo origen permite comprobar los bytes recibidos. La autenticación del editor mediante firmas independientes sigue pendiente.

La integración de AppImage admite ELF64 tipo 2 para x86-64 y AArch64. Comprueba la cabecera ELF, la arquitectura y el comienzo de SquashFS antes de usar unsquashfs. Lee el contenido de los miembros seleccionados con límites de tamaño. El programa descargado queda en un directorio privado de Kelowa dentro de XDG_DATA_HOME. El archivo de escritorio se publica únicamente si su nombre está libre. La reinstalación sobre un AppImage existente requiere retirarlo primero.

Los paquetes DEB pueden ejecutar scripts de mantenimiento con privilegios. Se consulta la arquitectura del paquete antes de entregarlo a APT. La revisión AUR de la interfaz abre el árbol de archivos publicado por la comunidad. Un flujo de compilación AUR debe fijar y verificar la revisión exacta aprobada antes de ejecutarla.

La identidad del catálogo depende del identificador AppStream y del origen. Una entrada externa del launcher conserva la procedencia «Desktop entry» mientras no se haya determinado su propietario. Las instalaciones de Flatpak de usuario y sistema que comparten un ID requieren más trabajo de desambiguación.
