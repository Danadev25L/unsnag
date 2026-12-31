#!/bin/sh
# Builds the programs for all systems on one Mac:   ship/build.sh
# or only for those that are named:                 ship/build.sh aarch64-unknown-linux-musl
# They go to dist/bin/<system>/. It needs rustup, and for Linux and Windows zig and `cargo install cargo-zigbuild`.
set -eu
cd "$(dirname "$0")/.."
all="aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-musl x86_64-unknown-linux-musl x86_64-pc-windows-gnu"
systems=${*:-$all}
name=$(sed -n 's/^name = "\(.*\)"$/\1/p' Cargo.toml | head -1)

# Another Rust, for example the one from Homebrew, knows only the system it runs on.
rust=$(dirname "$(rustup which rustc)")
PATH=$rust:$PATH
rustup target add $systems 2>/dev/null
out=$(cargo metadata --no-deps --format-version 1 | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')

# The folders of this computer have no business in a program for everybody. The last one that fits counts.
here=$(cd .. && pwd -P)
packages=${CARGO_HOME:-$HOME/.cargo}/registry/src
packages=$(echo "$packages"/*)
export RUSTFLAGS="--remap-path-prefix=$HOME=/home --remap-path-prefix=$packages=/crates --remap-path-prefix=$here=/src"
export CFLAGS="-ffile-prefix-map=$HOME=/home -ffile-prefix-map=$packages=/crates"
# Starts on macOS 11 and everything after it
export MACOSX_DEPLOYMENT_TARGET=11.0

build() { # <cargo command> <systems>
  how=$1
  shift
  [ $# -eq 0 ] && return
  cargo "$how" --release --locked $(printf -- '--target %s ' "$@")
}
mac='' other=''
for s in $systems; do
  case $s in *-apple-*) mac="$mac $s" ;; *) other="$other $s" ;; esac
done
# The tool of Rust that takes out the names of functions does not start on every Mac. The one of Apple does it below.
(export CARGO_PROFILE_RELEASE_STRIP=false; build build $mac)
build zigbuild $other

for s in $systems; do
  end=''
  case $s in *windows*) end=.exe ;; esac
  mkdir -p "dist/bin/$s"
  cp "$out/$s/release/$name$end" "dist/bin/$s/"
  case $s in *-apple-*)
    codesign --remove-signature "dist/bin/$s/$name"
    strip "dist/bin/$s/$name"
    # Without any signature, even one without a name, a Mac with an Apple chip starts nothing.
    codesign --sign - --identifier "$name" "dist/bin/$s/$name" ;;
  esac
  if strings -a "dist/bin/$s/$name$end" | grep -F "$HOME"; then
    echo "The program for $s contains a folder of this computer." >&2
    exit 1
  fi
  echo "$s: $(($(wc -c < "dist/bin/$s/$name$end") / 1000000)) MB"
done
