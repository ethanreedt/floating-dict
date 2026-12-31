#!/bin/bash
# Makes the ready-to-run download, dist/floating-dict-x86_64-linux.tar.xz.
# It holds the program, the dictionary and everyone's licences, laid out to
# be unpacked over ~/.local. Run `make data` first.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")/.."
target=x86_64-unknown-linux-gnu
dict=${XDG_DATA_HOME:-$HOME/.local/share}/fdict/en.fdict
root=dist/root
rm -rf "$root"
mkdir -p "$root"

# Without this the program would carry the path of the home it was built in.
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo/registry/src=/deps --remap-path-prefix=$PWD=/fdict --remap-path-prefix=$HOME=/home"
CARGO_TARGET_DIR=target/dist cargo build --release --locked -p fdict
if strings target/dist/release/fdict | grep -qF "$HOME"; then
    echo "the program contains $HOME" >&2
    exit 1
fi

install -Dm755 target/dist/release/fdict "$root/bin/fdict"
install -Dm644 contrib/fdict.desktop "$root/share/applications/fdict.desktop"
install -Dm644 "$dict" "$root/share/fdict/en.fdict"
install -d "$root/share/man/man1"
scdoc < contrib/fdict.1.scd > "$root/share/man/man1/fdict.1"
doc=$root/share/doc/fdict
install -Dm644 -t "$doc" LICENSE contrib/CREDITS crates/fdict/fonts/OFL.txt contrib/config.example

# The licences of the libraries compiled into the program.
cargo tree --locked -p fdict -e normal --prefix none --target $target -f '{p}' | awk '/ v[0-9]/ && !/\(\// {print $1, substr($2, 2)}' | sort -u |
    while read -r name version; do
        for f in "$HOME"/.cargo/registry/src/*/"$name-$version"/{LICENSE,LICENCE,COPYING,UNLICENSE}*; do
            [ -f "$f" ] && printf '\n==== %s %s: %s ====\n\n' "$name" "$version" "$(basename "$f")" && cat "$f"
        done
    done > "$doc/LIBRARIES" || true

# Only files are listed, so unpacking leaves existing folders as they are.
(cd "$root" && find . -type f -printf '%P\0' | sort -z |
    tar --null -T - --owner=0 --group=0 --numeric-owner -c) | xz -T0 -6 > dist/floating-dict-x86_64-linux.tar.xz
rm -rf "$root"
(cd dist && sha256sum floating-dict-x86_64-linux.tar.xz | tee SHA256SUMS)
