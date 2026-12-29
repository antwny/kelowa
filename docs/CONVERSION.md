# Local DEB/RPM to AppImage conversion (experimental)

In **Downloads**, choose **Convert DEB/RPM to AppImage**, select one trusted
package and confirm. This is separate from package installation. No root,
native package manager, network access or maintainer scripts are required.
The same conversion is available from the command line:

```sh
kelowa --convert-appimage ./example.deb
kelowa --convert-appimage ./example.rpm
```

The CLI prints the result path. Files go to
`$XDG_DATA_HOME/kelowa-store/downloads` (normally under `~/.local/share`).
Existing files are not overwritten. Only the GUI adds a download history row.

## Requirements

- `bsdtar`, `readelf` and `mksquashfs`. On Linux with Homebrew:
  `brew install libarchive binutils squashfs`. The converter also checks
  the prefix's `bin` and the corresponding formula's `opt/.../bin`.
- A trusted, standalone, native AppImage type 2 runtime. Builders can set
  `RUNTIME_FILE=/absolute/path/to/runtime-x86_64` when running
  `packaging/build-appimage.sh` to include it. Otherwise set
  `KELOWA_APPIMAGE_RUNTIME` to its absolute path. Obtain and verify it
  independently from [AppImage/type2-runtime](https://github.com/AppImage/type2-runtime/releases).
  The format check does not authenticate its publisher.
- A single graphical desktop entry, PNG or SVG icon and native ELF executable
  in `/usr/bin` or `/opt`, with a simple Exec line. No wrappers, services,
  multiple launchers or arbitrary command flags. Package scripts are not run.

## Libraries and limitations

The converter reads ELF dependency tags without launching the application.
It uses packaged files first, then common host library directories. Missing
SONAMEs are sought in `KELOWA_APPIMAGE_LIB_DIRS` (colon-separated absolute
directories), then `$HOMEBREW_PREFIX/lib` and `opt/*/lib`. The default prefix
is `/home/linuxbrew/.linuxbrew`. No formulas are installed automatically.
The host still supplies glibc, graphics drivers and desktop services.

For libraries loaded via `dlopen`, specify additional colon-separated
SONAMEs. For example, on a machine with GTK 3 and WebKitGTK 4.1 but without
Ayatana, put trusted, compatible Ayatana and DBusMenu libraries and their
SONAME links in one directory and run:

```sh
KELOWA_APPIMAGE_LIB_DIRS="$HOME/compat/lib" \
KELOWA_APPIMAGE_EXTRA_LIBS=libayatana-appindicator3.so.1 \
kelowa --convert-appimage ./Lumo_0.5.12_amd64.deb
```

An AppImage is not a sandbox. Use trusted inputs only and allow space for the
uncompressed archive and output. Matching ELF architecture and SONAME does
not guarantee ABI compatibility. Absolute resource paths, plugins, privileged
helpers and vendor-specific sandbox requirements can prevent startup. Do not
disable sandboxing to work around these failures. Check redistribution terms
for the original software and each library before sharing any resulting file.

## Smoke test

As a non-root user with a C compiler, `dpkg-deb`, `rpmbuild` and the tools
above, run `packaging/test-converter.sh /path/to/kelowa`. It builds its own
DEB and RPM, checks missing dependencies and collisions, and runs only its
own generated test programs using extraction mode.
