PREFIX ?= /usr/local
CARGO_TARGET_DIR ?= target
BINARY ?= $(CARGO_TARGET_DIR)/release/ember
VERSION = $(shell sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
.PHONY: build install check app
ifeq ($(shell uname),Darwin)
# macOS 11 is the oldest release with every API that Ember uses.
export MACOSX_DEPLOYMENT_TARGET ?= 11.0
APPDIR ?= /Applications
APP = $(CARGO_TARGET_DIR)/release/Ember.app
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
	cp "$(BINARY)" "$(APP)/Contents/MacOS/ember"
	sed 's/@VERSION@/$(VERSION)/' packaging/macos/Info.plist > "$(APP)/Contents/Info.plist"
	cp packaging/macos/Ember.icns "$(APP)/Contents/Resources/"
	cp LICENSE THIRD-PARTY.txt THEMES.txt config.example.toml README.md GUIDE.md MACOS.md COMPATIBILITY.md docs/actions.md "$(APP)/Contents/Resources/docs/"
	cp vendor/alacritty_terminal/LICENSE-APACHE "$(APP)/Contents/Resources/docs/"
	codesign --force --sign "$(SIGN)" "$(APP)"
install: app
	mkdir -p "$(DESTDIR)$(APPDIR)"
	rm -rf "$(DESTDIR)$(APPDIR)/Ember.app"
	cp -R "$(APP)" "$(DESTDIR)$(APPDIR)/Ember.app"
else
	desktop-file-validate packaging/ember.desktop
install:
	install -Dm755 "$(BINARY)" "$(DESTDIR)$(PREFIX)/bin/ember"
	install -Dm644 packaging/ember.desktop "$(DESTDIR)$(PREFIX)/share/applications/ember.desktop"
	install -Dm644 packaging/ember.svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/ember.svg"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/ember"
	install -m644 LICENSE THIRD-PARTY.txt THEMES.txt config.example.toml README.md GUIDE.md MACOS.md COMPATIBILITY.md BENCHMARKS.md benchmark*.json "$(DESTDIR)$(PREFIX)/share/doc/ember/"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/images"
	install -m644 docs/actions.md "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/"
	install -m644 docs/images/* "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/images/"
	install -Dm644 vendor/alacritty_terminal/LICENSE-APACHE "$(DESTDIR)$(PREFIX)/share/doc/ember/LICENSE-APACHE"
endif
