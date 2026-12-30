PREFIX ?= $(HOME)/.local
BIN = target/release

.PHONY: build data install uninstall test ui-test bench

build:
	cargo build --release

# Download the sources (once) and compile the dictionary.
data: build
	tools/fetch-sources.sh
	$(BIN)/fdict-build

install: build
	install -Dm755 $(BIN)/fdict $(DESTDIR)$(PREFIX)/bin/fdict
	install -Dm644 contrib/fdict.desktop $(DESTDIR)$(PREFIX)/share/applications/fdict.desktop
	install -d $(DESTDIR)$(PREFIX)/share/man/man1
	scdoc < contrib/fdict.1.scd > $(DESTDIR)$(PREFIX)/share/man/man1/fdict.1

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/fdict \
	      $(DESTDIR)$(PREFIX)/share/applications/fdict.desktop \
	      $(DESTDIR)$(PREFIX)/share/man/man1/fdict.1

test:
	cargo test --workspace
	cargo clippy --workspace --all-targets -- -D warnings

# Drives the real window in a headless compositor. Needs sway and wtype.
ui-test: build
	tools/ui-test.sh $(BIN)/fdict

bench:
	cargo run --release -p fdict-core --example bench
