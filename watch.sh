#!/usr/bin/env bash
set -euo pipefail

repo=DannyMang/origami
owner=${repo%/*}
site=https://origami.video
fail() {
  echo "$1" >&2
  exit 1
}
[ $# = 0 ] || [ "$1" = full ] || fail "usage: ./watch.sh [full]"
full=${1:-}
[ -z "$full" ] || command -v codesign > /dev/null || fail "./watch.sh full checks signatures, so it needs macOS"
work=$(mktemp -d)
trap 'hdiutil detach -quiet "$work/at" 2> /dev/null || true; rm -rf "$work"' EXIT
seen=$work/seen
[ -n "$full" ] || seen=${WATCH_SEEN:-$seen}
touch "$seen"
found=
differs() {
  echo "$1" >&2
  found=1
}
get() {
  curl -fsSL --proto-redir =https --connect-timeout 10 --max-time 120 --retry 3 --retry-delay 10 --retry-all-errors "$@"
}
api() {
  local wait
  for wait in 10 30 0; do
    if gh api "$@" > "$work/api"; then
      cat "$work/api"
      return
    fi
    sleep "$wait"
  done
  return 1
}
answer() {
  get --no-fail -I -o /dev/null -w '%{http_code}' "$1" || true
}
etag() {
  tr -d '\r' < "$1" | awk '/^HTTP\// { e = "" } tolower($1) == "etag:" && $2 ~ /^"[0-9a-f]+(-[0-9]+)?"$/ { e = $2 } END { print e }'
}
look() {
  get -I -H "Sec-Fetch-Mode: navigate" -o "$work/head" "$1" && etag "$work/head"
}
has() {
  [[ $1 != *$'\n'* ]] && grep -qxF -- "$1" "$seen"
}
same() {
  local url=$1 keep=$2 what=$3 now got sum
  shift 3
  now=$(look "$url") || {
    differs "$url does not answer"
    return
  }
  [ -n "$now" ] || {
    differs "$url sends no storage ETag, so it is not downloaded"
    return
  }
  for sum in "$@"; do
    [ -z "$sum" ] || ! has "$now $sum" || return 0
  done
  get -D "$work/sent" -o "$work/got" "$url" || {
    differs "could not download $url"
    return
  }
  got=sha256:$(shasum -a 256 "$work/got" | cut -d' ' -f1)
  for sum in "$@"; do
    if [ -n "$sum" ] && [ "$got" = "$sum" ]; then
      mv "$work/got" "$keep"
      now=$(etag "$work/sent")
      [ -n "$now" ] || {
        differs "$url sent no storage ETag with its download, so nothing can be tied to it"
        return
      }
      echo "$now $sum" >> "$seen"
      return
    fi
  done
  differs "$url is not $what"
}
tie() {
  local url=$1 what=$2 now sum
  shift 2
  now=$(look "$url") || {
    differs "$url does not answer"
    return
  }
  [ -n "$now" ] || {
    differs "$url sends no storage ETag, so it cannot be compared"
    return
  }
  for sum in "$@"; do
    [ -z "$sum" ] || ! has "$now $sum" || return 0
  done
  case $now in
    *-*)
      differs "$url was stored in parts, so its ETag cannot show whether it is $what"
      return
      ;;
  esac
  for sum in "$@"; do
    [ -z "$sum" ] || ! grep -qE "^\"[0-9a-f]+(-[0-9]+)?\" $sum\$" "$seen" || {
      differs "$url has another ETag than the verified copy of $what"
      return
    }
  done
  differs "$url has no verified copy to be compared with"
}
pin() {
  local was
  was=$(awk -v name="$1" '$1 == name { print $2; exit }' "$seen")
  [ -n "$was" ] || echo "$1 $2" >> "$seen"
  [ -z "$was" ] || [ "$was" = "$2" ] || differs "$3"
}

api --paginate "repos/$repo/releases?per_page=100" --jq '.[] | select(.draft | not)' > "$work/releases" || fail "could not read the releases of $repo from GitHub"
jq -r --arg owner "$owner" '
  .tag_name as $tag
  | .published_at as $out
  | ([.body // "" | scan("SHA-256 of Origami.dmg: ([0-9a-f]{64})")[0]] | first) as $said
  | (select($tag | test("^v[0-9]+\\.[0-9]+\\.[0-9]+$") | not) | "release \($tag) is not named like v1.2.3"),
    (select(.author.login != $owner) | "\($tag) was published by \(.author.login), not \($owner)"),
    (select((.prerelease | not) and all(.assets[]; .name != "Origami.dmg")) | "\($tag) has no Origami.dmg"),
    (.assets[] | select(.uploader.login != $owner) | "\($tag): \(.name) was uploaded by \(.uploader.login), not \($owner)"),
    (.assets[] | select(.created_at > $out) | "\($tag): \(.name) was uploaded after the release was published"),
    (.assets[] | select(.name == "Origami.dmg" and .digest != "sha256:\($said)") | "\($tag): Origami.dmg is not the file its release notes name")
' "$work/releases" > "$work/said"
while read -r line; do
  differs "$line"
done < "$work/said"

api --paginate "repos/$repo/git/matching-refs/tags/v" --jq '.[] | .ref + " " + .object.sha' > "$work/tags" || fail "could not read the tags of $repo from GitHub"
while read -r ref sha; do
  tag=${ref#refs/tags/}
  [[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
    differs "tag $tag is not named like v1.2.3"
    continue
  }
  [[ $sha =~ ^[0-9a-f]{40}$ ]] || fail "GitHub names no commit for $tag"
  pin "$ref" "$sha" "$tag has moved since an earlier check"
  on=$(api "repos/$repo/compare/main...$ref" --jq '.status + " " + (.merge_base_commit.commit.message | split("\n")[0])') || fail "could not compare $tag with main on GitHub"
  case $on in
    "behind Release ${tag#v}" | "identical Release ${tag#v}") ;;
    behind* | identical*) differs "$tag marks the commit \"${on#* }\", not \"Release ${tag#v}\"" ;;
    *) differs "$tag marks a commit that is not on main" ;;
  esac
done < "$work/tags"

get -o "$work/3d.json" "$site/plugins/3d.json" || fail "could not read $site/plugins/3d.json"
plug=$(jq -er .version "$work/3d.json") || fail "$site/plugins/3d.json names no version"
sum=$(jq -er '.sha256 | ascii_downcase' "$work/3d.json") || fail "$site/plugins/3d.json names no sha256"
from=$(jq -er .url "$work/3d.json") || fail "$site/plugins/3d.json names no url"
if [[ ! $plug =~ ^[0-9]+(\.[0-9]+)*$ ]]; then
  differs "$site/plugins/3d.json names the version \"$plug\""
elif [[ ! $sum =~ ^[0-9a-f]{64}$ ]]; then
  differs "$site/plugins/3d.json names no SHA-256 of 64 hex digits"
elif [ "$from" != "$site/plugins/origami-3d-$plug" ]; then
  differs "$site/plugins/3d.json names $from, not $site/plugins/origami-3d-$plug"
else
  pin "$from" "sha256:$sum" "$site/plugins/3d.json gives $from another SHA-256 than an earlier check saw"
  same "$from" "$work/plugin" "the file $site/plugins/3d.json names" "sha256:$sum"
fi

api "repos/$repo/releases/latest" > "$work/latest" || fail "could not read the latest release of $repo from GitHub"
newest=$(jq -r .tag_name "$work/latest")
newer=$(jq -r '.assets[] | select(.name == "Origami.dmg") | .digest' "$work/latest")
fresh=$(jq 'now - (.published_at | fromdateiso8601) < 3600' "$work/latest")
[[ $newer =~ ^sha256:[0-9a-f]{64}$ ]] || newer=
get -o "$work/feed" "$site/latest.json" || fail "could not read $site/latest.json"
version=$(jq -er .version "$work/feed") || fail "$site/latest.json names no version"
url=$(jq -er .url "$work/feed") || fail "$site/latest.json names no url"
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$site/latest.json names the version \"$version\""
[ "v$version" = "$newest" ] || [ "$fresh" = true ] || differs "$site/latest.json offers $version, but the latest release on GitHub is $newest"
[ "$url" = "$site/Origami.dmg" ] || differs "$site/latest.json sends downloads to $url, not $site/Origami.dmg"
want=$(jq -r --arg tag "v$version" 'select(.tag_name == $tag) | .assets[] | select(.name == "Origami.dmg") | .digest' "$work/releases")
[[ $want =~ ^sha256:[0-9a-f]{64}$ ]] || want=
what="the Origami.dmg of GitHub release v$version"
kept=$site/Origami-$version.dmg
if [ -z "$want" ]; then
  differs "$site/latest.json offers $version, but GitHub release v$version has no Origami.dmg to compare with"
else
  case $(answer "$kept") in
    200) same "$kept" "$work/image" "$what" "$want" ;;
    404) differs "$kept is missing, so ./rollback.sh $version cannot go back to it" ;;
    *) differs "$kept does not answer" ;;
  esac
fi
next=$site/Origami-${newest#v}.dmg
if [ "$newest" != "v$version" ] && [ -n "$newer" ] && [[ $newest =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] && [ "$(answer "$next")" = 200 ]; then
  same "$next" "$work/image" "the Origami.dmg of GitHub release $newest" "$newer"
fi
tie "$site/Origami.dmg" "$what" "$want" "$newer"

if [ -n "$full" ] && [ -f "$work/image" ] && [ -f "$work/plugin" ]; then
  hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$work/at" "$work/image"
  team=$(codesign -dv "$work/at/Origami.app" 2>&1 | sed -n 's/^TeamIdentifier=//p' || true)
  hdiutil detach -quiet "$work/at"
  rule="=identifier \"video.origami.app.3d\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$team\""
  [[ $team =~ ^[A-Z0-9]{10}$ ]] && codesign --verify --strict -R "$rule" "$work/plugin" 2> /dev/null || differs "$from is not signed as video.origami.app.3d by the Apple team that signed the app in the release's Origami.dmg"
fi

[ -z "$found" ] || exit 1
echo "origami.video offers Origami $version and 3D plugin $plug as released"
