PREFIX ?= /usr/local
BINARY ?= target/release/kelowa
ID = io.github.antwny.Kelowa

.PHONY: build install
build:
	cargo build --locked --release -p kelowa-app

install:
	install -Dm755 "$(BINARY)" "$(DESTDIR)$(PREFIX)/bin/kelowa"
	install -Dm644 packaging/$(ID).desktop "$(DESTDIR)$(PREFIX)/share/applications/$(ID).desktop"
	install -Dm644 assets/icons/$(ID).svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/$(ID).svg"
	install -Dm644 packaging/$(ID).metainfo.xml "$(DESTDIR)$(PREFIX)/share/metainfo/$(ID).metainfo.xml"
	install -Dm644 packaging/$(ID).xml "$(DESTDIR)$(PREFIX)/share/mime/packages/$(ID).xml"
	install -Dm644 LICENSE "$(DESTDIR)$(PREFIX)/share/licenses/kelowa/COPYING"
	case "$(PREFIX)/" in "$(HOME)/"*) icon="$(PREFIX)/share/icons/hicolor/scalable/apps/$(ID).svg"; bin="$(PREFIX)/bin/kelowa"; escaped_icon=$$(printf '%s' "$$icon" | sed 's/[\\&|]/\\&/g'); escaped_bin=$$(printf '%s' "$$bin" | sed 's/[\\&|]/\\&/g'); sed -i "s|^Icon=$(ID)$$|Icon=$$escaped_icon|; s|^Exec=kelowa %F$$|Exec=\"$$escaped_bin\" %F|; s|^TryExec=kelowa$$|TryExec=$$escaped_bin|" "$(DESTDIR)$(PREFIX)/share/applications/$(ID).desktop" ;; esac
	if [ -z "$(DESTDIR)" ] && command -v update-desktop-database >/dev/null 2>&1; then update-desktop-database "$(PREFIX)/share/applications" >/dev/null 2>&1 || true; fi
	if [ -z "$(DESTDIR)" ] && command -v update-mime-database >/dev/null 2>&1; then update-mime-database "$(PREFIX)/share/mime" >/dev/null 2>&1 || true; fi
