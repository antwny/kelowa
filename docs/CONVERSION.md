# Local DEB/RPM to AppImage conversion (experimental)

In **Downloads**, choose **Convert DEB/RPM to AppImage**, select one trusted
package and confirm. This is separate from package installation. No root,
native package manager or maintainer scripts are required. The first
conversion may download the small AppImage runtime once if it is not bundled
with Kelowa; package extraction itself runs locally.
The same conversion is available from the command line:

```sh
kelowa --convert-appimage ./example.deb
kelowa --convert-appimage ./example.rpm
```

The CLI prints the result path. Files go to
`$XDG_DATA_HOME/kelowa-store/downloads` (normally under `~/.local/share`) as
`name-deb-ARCH.AppImage` or `name-rpm-ARCH.AppImage`. Existing files are not
overwritten. Only the GUI adds a download history row.

## Requirements

- `bsdtar`, `readelf` and `mksquashfs`. On Linux with Homebrew:
  `brew install libarchive binutils squashfs`. The converter also checks
  the prefix's `bin` and the corresponding formula's `opt/.../bin`.
- A trusted, standalone, native AppImage type 2 runtime. A build can bundle
  one by setting `RUNTIME_FILE=/absolute/path/to/runtime-x86_64` when running
  `packaging/build-appimage.sh`. Without a bundled runtime, Kelowa downloads a
  pinned release from
  [AppImage/type2-runtime](https://github.com/AppImage/type2-runtime/releases),
  verifies its SHA-256 and caches it under
  `$XDG_CACHE_HOME/kelowa-store/runtime`. Set `KELOWA_APPIMAGE_RUNTIME` to an
  absolute path to use an explicitly chosen runtime instead; that override is
  only checked for the expected format, not authenticated.
- A single graphical desktop entry, PNG or SVG icon and native ELF executable
  in `/usr/bin` or `/opt`, with a simple Exec line. No wrappers, services,
  multiple launchers or arbitrary command flags. Package scripts are not run.
- Packages are rejected before extraction if their contents would expand past
  8 GiB or contain more than 200,000 entries. Listings larger than 8 MiB
  are rejected rather than checked only partially. File permissions in the staged
  AppDir are normalized so the resulting AppImage stays readable regardless of
  the user's umask.

## Browser sign-in

For Claude and Lumo, conversion preserves the declared `claude://` or
`proton-lumo://` handler when the original launcher accepts URLs. Install the
converted AppImage using Kelowa before starting sign-in. Running a standalone
file does not register it with the desktop. Reconvert and reinstall older
images. Other integration tools must also preserve `MimeType` and `%u`/`%U`.

Check the association with `gio mime x-scheme-handler/claude` or
`gio mime x-scheme-handler/proton-lumo`. Kelowa does not override an existing
default. Select the trusted app you started sign-in from. The app, not Kelowa,
receives and validates the callback. Never share the login URL.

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
