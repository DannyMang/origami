#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=origami"
fail() {
  echo "$1" >&2
  exit 1
}
signed() {
  [ -n "${SIGN_ID:-}" ] || fail "set SIGN_ID to the Developer ID Application identity that signs Origami"
  ids=$(security find-identity -v -p codesigning) || fail "could not list the signing identities in the keychain with security find-identity"
  team=$(awk -v id="$SIGN_ID" 'index($0, id)' <<< "$ids" | sed -n 's/.*"Developer ID Application: .* (\([A-Z0-9]\{10\}\))"$/\1/p' | sort -u)
  [[ $team =~ ^[A-Z0-9]{10}$ ]] || fail "SIGN_ID names no single Developer ID Application identity in the keychain"
  codesign --verify --strict -R "=identifier \"video.origami.app.3d\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$team\"" "$1" || fail "$1 is not signed by the team of SIGN_ID as video.origami.app.3d, so Origami would refuse it: build it again with SIGN_ID set"
}
if [ "${1:-}" = publish ]; then
  dry=
  down=
  for arg in "${@:2}"; do
    case $arg in
      --dry-run) dry=1 ;;
      --allow-version-downgrade) down=1 ;;
      *) fail "usage: ./plugin.sh publish [--dry-run] [--allow-version-downgrade]" ;;
    esac
  done
  [ -f dist/3d.json ] || fail "dist/3d.json is missing: build first with ./plugin.sh"
  version=$(jq -r .version dist/3d.json)
  name=plugins/origami-3d-$version
  plugin=$PWD/dist/origami-3d-$version
  [ -f "$plugin" ] || fail "$plugin is missing: build first with ./plugin.sh"
  [ "$(jq -r .url dist/3d.json)" = "https://origami.video/$name" ] || fail "dist/3d.json does not point at https://origami.video/$name"
  [ "$(shasum -a 256 "$plugin" | cut -d' ' -f1)" = "$(jq -r .sha256 dist/3d.json)" ] || fail "the SHA-256 in dist/3d.json is not that of $plugin: build again with ./plugin.sh"
  signed "$plugin"
  [ "$("$plugin" --version)" = "$version" ] || fail "$plugin does not report version $version"
  bucket=$(sed -n 's/.*"bucket_name": "\([^"]*\)".*/\1/p' docs/wrangler.jsonc)
  [ -n "$bucket" ] || fail "docs/wrangler.jsonc names no bucket"
  put() {
    if [ -n "$dry" ]; then
      echo "dry run: would upload $1 as $2"
    else
      (cd docs && bun install --frozen-lockfile && bun x wrangler r2 object put "$bucket/$2" --file "$1" --content-type "$3" --remote)
    fi
  }
  live=$(curl -fsS https://origami.video/plugins/3d.json | jq -r .version) || fail "could not read https://origami.video/plugins/3d.json"
  if [ "$version" != "$live" ] && [ "$(printf '%s\n' "$version" "$live" | sort -V | head -1)" = "$version" ]; then
    [ -n "$down" ] || fail "this would move the plugin feed DOWN from $live to $version and offer the older plugin to everyone. Raise the version in origami-3d/Cargo.toml and build again. --allow-version-downgrade forces it"
  fi
  work=$(mktemp -d)
  trap 'rm -rf "$work"' EXIT
  found=$(curl -s -o "$work/kept" -w '%{http_code}' "https://origami.video/$name")
  case $found in
    200) cmp -s "$work/kept" "$plugin" || fail "$name is already stored and differs from $plugin: a stored version is never replaced, so raise the version in origami-3d/Cargo.toml" ;;
    404)
      put "$plugin" "$name" application/octet-stream
      [ -n "$dry" ] || curl -fsS "https://origami.video/$name" | cmp -s - "$plugin" || fail "https://origami.video/$name does not serve what was uploaded: the feed was left as it is"
      ;;
    *) fail "could not ask origami.video for $name: HTTP $found" ;;
  esac
  echo "feed: $live -> $version"
  put "$PWD/dist/3d.json" plugins/3d.json application/json
  exit
fi
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' origami-3d/Cargo.toml | head -1)
plugin=dist/origami-3d-$version

sed -i '' "/^name = \"origami-3d\"$/{n;s/^version = \".*\"$/version = \"$version\"/;}" origami-3d/Cargo.lock
cargo build --release --locked --manifest-path origami-3d/Cargo.toml
mkdir -p dist
cp "${CARGO_TARGET_DIR:-origami-3d/target}/release/origami-3d" "$plugin"
[ "$(strings -a "$plugin" | grep -cF "$HOME/")" = 0 ] || { echo "the plugin contains $HOME" >&2; exit 1; }
if [ -n "${SIGN_ID:-}" ]; then
  codesign --force --options runtime --timestamp --identifier video.origami.app.3d --sign "$SIGN_ID" "$plugin"
  signed "$plugin"
  echo "signing: Developer ID"
else
  echo "signing: none, a test build that ./plugin.sh publish refuses"
fi
[ "$("$plugin" --version)" = "$version" ] || { echo "the plugin does not report version $version" >&2; exit 1; }
sum=$(shasum -a 256 "$plugin" | cut -d' ' -f1)
echo "{ \"version\": \"$version\", \"url\": \"https://origami.video/plugins/origami-3d-$version\", \"sha256\": \"$sum\" }" > dist/3d.json

echo "plugin: $PWD/$plugin"
echo "feed: $PWD/dist/3d.json"
echo "to put it on origami.video: ./plugin.sh publish"
