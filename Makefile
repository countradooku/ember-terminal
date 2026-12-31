PREFIX ?= /usr/local
CARGO_TARGET_DIR ?= target
BINARY ?= $(CARGO_TARGET_DIR)/release/hioke
VERSION = $(shell sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
.PHONY: build install check app
ifeq ($(shell uname),Darwin)
# macOS 11 is the oldest release with every API that Hioke uses.
export MACOSX_DEPLOYMENT_TARGET ?= 11.0
APPDIR ?= /Applications
APP = $(CARGO_TARGET_DIR)/release/Hioke.app
SIGN ?= -
endif
build:
	cargo build --locked --release
check:
	cargo fmt --all --check
	cargo clippy --workspace --release --all-targets --locked -- -D warnings
	cargo test --workspace --release --locked
ifeq ($(shell uname),Darwin)
	plutil -lint packaging/macos/Info.plist
app: build
	rm -rf "$(APP)"
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources/docs"
	cp "$(BINARY)" "$(APP)/Contents/MacOS/hioke"
	sed 's/@VERSION@/$(VERSION)/' packaging/macos/Info.plist > "$(APP)/Contents/Info.plist"
	cp packaging/macos/Hioke.icns "$(APP)/Contents/Resources/"
	cp LICENSE THIRD-PARTY.txt THEMES.txt config.example.toml README.md GUIDE.md MACOS.md COMPATIBILITY.md docs/actions.md "$(APP)/Contents/Resources/docs/"
	cp vendor/alacritty_terminal/LICENSE-APACHE "$(APP)/Contents/Resources/docs/"
	codesign --force --sign "$(SIGN)" "$(APP)"
install: app
	mkdir -p "$(DESTDIR)$(APPDIR)"
	rm -rf "$(DESTDIR)$(APPDIR)/Hioke.app"
	cp -R "$(APP)" "$(DESTDIR)$(APPDIR)/Hioke.app"
else
	desktop-file-validate packaging/hioke.desktop
install:
	install -Dm755 "$(BINARY)" "$(DESTDIR)$(PREFIX)/bin/hioke"
	install -Dm644 packaging/hioke.desktop "$(DESTDIR)$(PREFIX)/share/applications/hioke.desktop"
	install -Dm644 packaging/hioke.png "$(DESTDIR)$(PREFIX)/share/icons/hicolor/128x128/apps/hioke.png"
	install -Dm644 packaging/hioke.svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/hioke.svg"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/hioke"
	install -m644 LICENSE THIRD-PARTY.txt THEMES.txt config.example.toml README.md GUIDE.md MACOS.md COMPATIBILITY.md BENCHMARKS.md benchmark*.json "$(DESTDIR)$(PREFIX)/share/doc/hioke/"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/hioke/docs/images"
	install -m644 docs/actions.md "$(DESTDIR)$(PREFIX)/share/doc/hioke/docs/"
	install -m644 docs/images/* "$(DESTDIR)$(PREFIX)/share/doc/hioke/docs/images/"
	install -Dm644 vendor/alacritty_terminal/LICENSE-APACHE "$(DESTDIR)$(PREFIX)/share/doc/hioke/LICENSE-APACHE"
endif
