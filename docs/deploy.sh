#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
fail() {
  echo "$1" >&2
  exit 1
}
change=
down=
tree=
for arg in "$@"; do
  case $arg in
    --allow-version-change) change=1 ;;
    --allow-version-downgrade) down=1 ;;
    --allow-any-tree) tree=1 ;;
    *) fail "usage: ./deploy.sh [--allow-version-change] [--allow-version-downgrade] [--allow-any-tree]" ;;
  esac
done

if [ -z "$tree" ]; then
  [ "$(git branch --show-current)" = main ] || fail "deploy from main, or pass --allow-any-tree to publish this branch"
  [ -z "$(git status --porcelain)" ] || fail "commit or discard your changes first, or pass --allow-any-tree to publish them"
fi
ours=$(jq -r .version ../latest.json)
live=$(curl -fsS https://origami.video/latest.json | jq -r .version) || fail "could not read https://origami.video/latest.json"
if [ "$ours" != "$live" ]; then
  if [ "$(printf '%s\n' "$ours" "$live" | sort -V | head -1)" = "$ours" ]; then
    [ -n "$down" ] || fail "this would move latest.json DOWN from $live to $ours and stop offering $live. Check out a newer main, or use ../rollback.sh to withdraw $live. --allow-version-downgrade forces it"
  else
    [ -n "$change" ] || fail "this would move latest.json from $live to $ours, which offers $ours to everyone. A release does that with ../release.sh publish $ours. --allow-version-change forces it"
  fi
  curl -fsI "https://origami.video/Origami-$ours.dmg" > /dev/null || fail "no disk image is stored for $ours: publish it with ../image.sh first"
fi
if [ -f ../.env ]; then
  set -a
  . ../.env
  set +a
fi
if [ -n "${ORIGAMI_BEACON:-}" ]; then
  echo "page analytics: on, ORIGAMI_BEACON is set"
else
  echo "page analytics: off, ORIGAMI_BEACON is not set in .env"
fi
bun run site
bun x wrangler deploy

site=https://origami.video
get() { curl --fail --silent --show-error --location --max-time 30 --retry 3 --retry-delay 5 "$@"; }
get "$site/" | grep -q "<title>" || fail "deployed, but $site/ does not answer with a page"
get "$site/docs" | grep -q "<title>" || fail "deployed, but $site/docs does not answer with a page"
served=$(get "$site/latest.json" | jq -er .version) || fail "deployed, but $site/latest.json cannot be read"
[ "$served" = "$ours" ] || fail "deployed, but $site/latest.json names $served, not $ours"
get --head --output /dev/null "$(get "$site/latest.json" | jq -er .url)" || fail "deployed, but the disk image latest.json points to does not answer"
get "$site/plugins/3d.json" | jq -e . > /dev/null || fail "deployed, but $site/plugins/3d.json cannot be read"
echo "live: $site answers, latest.json names $served, the disk image and the plugin feed answer"
