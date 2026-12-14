#!/usr/bin/env bash
set -euo pipefail

fail() {
  echo "$1" >&2
  exit 1
}
[ $# -ge 2 ] || fail "usage: ./image.sh check <dmg> [--adhoc | --released] | ./image.sh publish <dmg> [--dry-run | --released]"
step=$1
flag=${3:-}
[ -f "$2" ] || fail "$2 is missing"
dmg=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
cd "$(dirname "$0")"
work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/at" 2> /dev/null || true; rm -rf "$work"' EXIT

if [ "$flag" != --adhoc ]; then
  spctl -a -t open --context context:primary-signature "$dmg" || fail "Gatekeeper refuses $dmg: it is not signed with a Developer ID and notarised"
  xcrun stapler validate -q "$dmg" || fail "$dmg has no notarisation ticket stapled to it"
fi
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$work/at" "$dmg"
app=$work/at/Origami.app
bin=$app/Contents/MacOS
codesign --verify --deep --strict "$app" || fail "the app in $dmg fails its signature check"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
if [ "$flag" != --adhoc ]; then
  spctl -a -t exec "$app" || fail "Gatekeeper refuses the app in $dmg"
fi
if [ "$flag" = --released ]; then
  released=$(gh release view "v$version" --json assets --jq '.assets[] | select(.name == "Origami.dmg") | .digest')
  [ "$released" = "sha256:$(shasum -a 256 "$dmg" | cut -d' ' -f1)" ] || fail "$dmg is not the Origami.dmg of the GitHub release v$version"
elif [ "$flag" != --adhoc ]; then
  team=$(codesign -dv "$app" 2>&1 | sed -n 's/^TeamIdentifier=//p')
  ids=$(security find-identity -v -p codesigning)
  grep -q "\"Developer ID Application: .*($team)\"$" <<< "$ids" || fail "the app in $dmg is signed by team $team, and this Mac holds no Developer ID of that team"
fi
[ "$(readlink "$bin/origami")" = origami-app ] || fail "origami is not a link to origami-app in $dmg"
[ "$(readlink "$bin/ffprobe")" = ffmpeg ] || fail "ffprobe is not a link to ffmpeg in $dmg"
[ "$(readlink "$work/at/Applications")" = /Applications ] || fail "$dmg has no link to Applications"
echo 'color("#203040").for(1)' > "$work/edit.js"
"$bin/origami" render "$work/edit.js" "$work/out.mp4" >&2 || fail "the origami in $dmg could not render"
seconds=$("$bin/ffprobe" -v error -show_entries format=duration -of csv=p=0 "$work/out.mp4")
[ "$seconds" = 1.000000 ] || fail "the origami in $dmg rendered $seconds seconds instead of 1"
hdiutil detach -quiet "$work/at"

case $step in
  check)
    echo "$version"
    exit
    ;;
  publish) ;;
  *) fail "unknown step $step" ;;
esac

feed=$(jq -r .version latest.json)
[ "$feed" = "$version" ] || fail "$dmg holds $version but latest.json names $feed"
git merge-base --is-ancestor "refs/tags/v$version^{commit}" HEAD 2> /dev/null || fail "the tag v$version does not exist or is not part of this branch"
bucket=$(sed -n 's/.*"bucket_name": "\([^"]*\)".*/\1/p' docs/wrangler.jsonc)
[ -n "$bucket" ] || fail "docs/wrangler.jsonc names no bucket"
put() {
  if [ "$flag" = --dry-run ]; then
    echo "dry run: would upload $dmg as $1"
  else
    (cd docs && bun install --frozen-lockfile && bun x wrangler r2 object put "$bucket/$1" --file "$dmg" --content-type application/x-apple-diskimage --remote)
  fi
}
kept=Origami-$version.dmg
found=$(curl -s -o "$work/kept" -w '%{http_code}' "https://origami.video/$kept")
case $found in
  200) cmp -s "$work/kept" "$dmg" || fail "$kept is already stored and differs from $dmg: a stored version is never replaced" ;;
  404) put "$kept" ;;
  *) fail "could not ask origami.video for $kept: HTTP $found" ;;
esac
put Origami.dmg
