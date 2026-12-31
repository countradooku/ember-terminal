PREFIX ?= /usr/local
CARGO_TARGET_DIR ?= target
BINARY ?= $(CARGO_TARGET_DIR)/release/ember
.PHONY: build install check
build:
	cargo build --locked --release
check:
	cargo fmt --all --check
	cargo clippy --workspace --release --all-targets --locked -- -D warnings
	cargo test --workspace --release --locked
	desktop-file-validate packaging/ember.desktop
install:
	install -Dm755 "$(BINARY)" "$(DESTDIR)$(PREFIX)/bin/ember"
	install -Dm644 packaging/ember.desktop "$(DESTDIR)$(PREFIX)/share/applications/ember.desktop"
	install -Dm644 packaging/ember.svg "$(DESTDIR)$(PREFIX)/share/icons/hicolor/scalable/apps/ember.svg"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/ember"
	install -m644 LICENSE THIRD-PARTY.txt THEMES.txt config.example.toml README.md GUIDE.md COMPATIBILITY.md BENCHMARKS.md benchmark*.json "$(DESTDIR)$(PREFIX)/share/doc/ember/"
	install -d "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/images"
	install -m644 docs/actions.md "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/"
	install -m644 docs/images/* "$(DESTDIR)$(PREFIX)/share/doc/ember/docs/images/"
	install -Dm644 vendor/alacritty_terminal/LICENSE-APACHE "$(DESTDIR)$(PREFIX)/share/doc/ember/LICENSE-APACHE"
