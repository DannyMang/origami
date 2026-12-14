#!/usr/bin/env bash
set -euo pipefail

site=https://origami.video
get() { curl --fail --silent --show-error --location --max-time 30 --retry 3 --retry-delay 5 "$@"; }
fail() {
  echo "$1" >&2
  exit 1
}
[[ $(get "$site/") == *"<title>"* ]] || fail "$site/ does not answer with a page"
[[ $(get "$site/docs") == *"<title>"* ]] || fail "$site/docs does not answer with a page"
version=$(get "$site/latest.json" | jq -er .version) || fail "$site/latest.json cannot be read"
get --head --output /dev/null "$(get "$site/latest.json" | jq -er .url)" || fail "the disk image latest.json points to does not answer"
get --head --output /dev/null "$site/Origami-$version.dmg" || fail "$site/Origami-$version.dmg does not answer, so $version could not be gone back to"
plugin=$(get "$site/plugins/3d.json" | jq -er .version) || fail "$site/plugins/3d.json cannot be read"
echo "$site answers: Origami $version, 3D plugin $plugin"
