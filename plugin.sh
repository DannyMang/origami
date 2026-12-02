#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=origami"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' origami-3d/Cargo.toml | head -1)
plugin=dist/origami-3d-$version

cargo build --release --manifest-path origami-3d/Cargo.toml
mkdir -p dist
cp "${CARGO_TARGET_DIR:-origami-3d/target}/release/origami-3d" "$plugin"
[ "$(strings -a "$plugin" | grep -cF "$HOME/")" = 0 ] || { echo "the plugin contains $HOME" >&2; exit 1; }
[ "$("$plugin" --version)" = "$version" ] || { echo "the plugin does not report version $version" >&2; exit 1; }
sum=$(shasum -a 256 "$plugin" | cut -d' ' -f1)
echo "{ \"version\": \"$version\", \"url\": \"https://origami.video/plugins/origami-3d-$version\", \"sha256\": \"$sum\" }" > dist/3d.json

echo "plugin: $PWD/$plugin"
echo "feed: $PWD/dist/3d.json"
