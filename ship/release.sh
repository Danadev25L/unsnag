#!/bin/sh
# Makes a complete release: builds for all systems, packs, and tries everything the way people will get it.
# It publishes nothing. Everything is in dist/ then, and the last lines say what to do with it.
set -eu
cd "$(dirname "$0")/.."
node ship/licenses.mjs --check
rm -rf dist
ship/build.sh
node ship/pack.mjs
node ship/try.mjs
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
cat << END

Nothing is online yet. To publish $version:
  1. commit Formula/ and server.json, tag it v$version, and push both
  2. gh release create v$version dist/release/*
  3. npm publish dist/npm/<file> for every line of dist/npm/order.txt, from top to bottom
  4. mcp-publisher login github && mcp-publisher publish     (brew install mcp-publisher)
END
