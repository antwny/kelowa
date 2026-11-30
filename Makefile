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
	install -Dm644 LICENSE "$(DESTDIR)$(PREFIX)/share/licenses/kelowa/COPYING"
