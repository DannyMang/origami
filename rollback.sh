#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
fail() {
  echo "$1" >&2
  exit 1
}
run() {
  if [ -n "$dry" ]; then
    echo "dry run: $*"
  else
    "$@"
  fi
}
version=
dry=
for arg in "$@"; do
  case $arg in
    --dry-run) dry=1 ;;
    *) version=$arg ;;
  esac
done
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "usage: ./rollback.sh <version to go back to, such as 0.3.0> [--dry-run]"
if [ -z "$dry" ]; then
  [ "$(git branch --show-current)" = main ] || fail "check out main first"
  [ -z "$(git status --porcelain)" ] || fail "commit or discard your changes first"
  git fetch -q origin main
  git merge-base --is-ancestor origin/main HEAD && git diff --quiet origin/main HEAD -- ':!latest.json' || fail "main here differs from main on GitHub: pull or push first"
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
dmg=$work/Origami.dmg

curl -fsS -o "$dmg" "https://origami.video/Origami-$version.dmg" || fail "no disk image is stored for $version: only versions published with ./image.sh can be gone back to"
[ "$(./image.sh check "$dmg" --released)" = "$version" ] || fail "the image stored for $version fails ./image.sh check or does not hold $version, so nothing was changed"
bad=$(jq -r .version latest.json)
if [ "$bad" = "$version" ]; then
  bad=$(jq -r '.withdrawn // [] | .[]' latest.json | sort -V | tail -1)
  [ -n "$bad" ] || fail "the image stored for $version passes every check, and latest.json already names $version: there is nothing to withdraw"
else
  [ "$(printf '%s\n' "$version" "$bad" | sort -V | head -1)" = "$version" ] || fail "$version is not older than $bad"
  echo "withdrawing $bad: latest.json goes back to $version and lists $bad as withdrawn"
  if [ -z "$dry" ]; then
    jq --arg good "$version" --arg bad "$bad" '.version = $good | .withdrawn = ((.withdrawn // []) + [$bad] | unique)' latest.json > "$work/latest.json"
    cp "$work/latest.json" latest.json
    git commit -m "Withdraw $bad" latest.json
  fi
fi

found=1
gh release view "v$bad" --json assets,isImmutable --jq 'if .isImmutable then empty else .assets[].name end' > "$work/assets" 2> "$work/error" || {
  grep -q "release not found" "$work/error" || fail "could not read the GitHub release v$bad, so nothing was published: $(cat "$work/error")"
  found=
}
if [ -n "$dry" ]; then
  echo "dry run: ./image.sh publish <the image stored for $version>"
else
  ./image.sh publish "$dmg" --released
fi
run gh release edit "v$version" --latest
if [ -n "$found" ]; then
  run gh release edit "v$bad" --prerelease --title "Origami $bad (withdrawn)"
  ! grep -qx Origami.dmg "$work/assets" || run gh release delete-asset "v$bad" Origami.dmg --yes
fi
run docs/deploy.sh --allow-version-downgrade
run git push origin main
