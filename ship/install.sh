#!/bin/sh
# Puts @TITLE@ @VERSION@ into ~/.local/bin, or into $PREFIX/bin:
#   curl -fsSL @SITE@/releases/latest/download/install.sh | sh
set -eu

name=@NAME@
version=@VERSION@
# Where the files are. For a mirror, or to try a release before it is out.
from=${FROM:-@SITE@/releases/download/v$version}
to=${PREFIX:-$HOME/.local}/bin
sums='@SUMS@'

stop() {
  echo "$name was not installed. $*" >&2
  exit 1
}

load() { # <address> <file>
  if command -v curl > /dev/null; then
    curl -fsSL --retry 2 -o "$2" "$1"
  elif command -v wget > /dev/null; then
    wget -qO "$2" "$1"
  else
    stop "It needs curl or wget."
  fi
}

sum() { # <file>
  if command -v sha256sum > /dev/null; then
    sha256sum "$1"
  elif command -v shasum > /dev/null; then
    shasum -a 256 "$1"
  else
    openssl dgst -sha256 -r "$1"
  fi | cut -d ' ' -f 1
}

main() {
  case $(uname -s) in
    Darwin) system=apple-darwin ;;
    Linux) system=unknown-linux-musl ;;
    *) stop "This script is for macOS and Linux. For Windows there is a zip file: @SITE@/releases" ;;
  esac
  case $(uname -m) in
    arm64 | aarch64) chip=aarch64 ;;
    x86_64 | amd64) chip=x86_64 ;;
    *) stop "There is no program for this processor ($(uname -m))." ;;
  esac
  # A terminal for Intel programs says Intel on a Mac with an Apple chip, too.
  if [ "$(sysctl -n hw.optional.arm64 2> /dev/null)" = 1 ]; then chip=aarch64; fi

  folder=$name-$version-$chip-$system
  right=$(echo "$sums" | grep " $folder.tar.gz$" | cut -d ' ' -f 1)
  [ -n "$right" ] || stop "There is no program for this system ($chip-$system)."

  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  load "$from/$folder.tar.gz" "$work/file.tar.gz" || stop "The download did not work: $from/$folder.tar.gz"
  [ "$(sum "$work/file.tar.gz")" = "$right" ] || stop "The download is not the file it should be, its SHA-256 sum is another one."
  tar -xzf "$work/file.tar.gz" -C "$work"
  mkdir -p "$to"
  # In one step, because an older version may be running at this moment.
  cp "$work/$folder/$name" "$to/.$name.new"
  mv -f "$to/.$name.new" "$to/$name"
  "$to/$name" --version > /dev/null || stop "The program is in $to, but it does not start here."
  echo "@TITLE@ $version is in $to"

  first=$(command -v "$name" || true)
  if [ "$first" = "$to/$name" ]; then
    echo "Try it: $name --help"
  elif [ -n "$first" ]; then
    echo "Your terminal finds another one first: $first"
  else
    case ${SHELL:-} in
      */zsh) line="echo 'export PATH=\"$to:\$PATH\"' >> ~/.zshrc" ;;
      */fish) line="fish_add_path $to" ;;
      */bash) line="echo 'export PATH=\"$to:\$PATH\"' >> ~/.bashrc" ;;
      *) line="echo 'export PATH=\"$to:\$PATH\"' >> ~/.profile" ;;
    esac
    printf 'Your terminal does not look there yet. Run this once, and open a new terminal:\n  %s\n' "$line"
  fi
}

# At the very end, so that half a download does nothing.
main
