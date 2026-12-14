#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"
version=
dry=
adhoc=
publish=
for arg in "$@"; do
  case $arg in
    --dry-run) dry=1 ;;
    --adhoc) adhoc=--adhoc ;;
    publish) publish=1 ;;
    *) version=$arg ;;
  esac
done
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
fingerprint() {
  git diff --no-ext-diff --no-textconv --no-color --binary "$@" | shasum -a 256 | cut -d' ' -f1
}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "usage: ./release.sh <version, such as 0.2.0> [--dry-run] [--adhoc], then ./release.sh publish <version> [--dry-run]"
tag=v$version
source=dist/ffmpeg-$(sed -n 's/^VERSION=//p' ffmpeg.sh).tar.xz
dav1d=dist/dav1d-$(sed -n 's/^DAV1D=//p' ffmpeg.sh).tar.xz
crates=(origami-lang origami-engine origami-app)
log=docs/pages/08-changelog.md
date=$(date '+%b %-d, %Y')
heading=$(grep -m1 '^## .* (not yet released)$' "$log" || true)

[ "$(git branch --show-current)" = main ] || fail "check out main first"
git fetch -q origin main
(cd docs && bun install --frozen-lockfile)

if [ -n "$publish" ]; then
  [ -z "$adhoc" ] || fail "an ad-hoc build is never published"
  git merge-base --is-ancestor origin/main HEAD || fail "main on GitHub has moved since the build: pull it and build $version again"
  feed=$(jq -r .version latest.json)
  [ "$feed" = "$version" ] || fail "latest.json names $feed: build first with ./release.sh $version"
  for file in dist/Origami.dmg dist/notes.md dist/head "$source" "$dav1d"; do
    [ -f "$file" ] || fail "$file is missing: build first with ./release.sh $version"
  done
  grep -qxF "SHA-256 of Origami.dmg: $(shasum -a 256 dist/Origami.dmg | cut -d' ' -f1)" dist/notes.md || fail "dist/Origami.dmg is not the image ./release.sh $version built: build it again"
  [ "$(./image.sh check dist/Origami.dmg)" = "$version" ] || fail "dist/Origami.dmg fails ./image.sh check or does not hold $version"
  gh auth status > /dev/null || fail "sign in to GitHub first with gh auth login"
  live=$(curl -fsS https://origami.video/latest.json | jq -er .version) || fail "could not read https://origami.video/latest.json"
  [ "$(printf '%s\n' "$live" "$version" | sort -V | head -1)" = "$live" ] || fail "origami.video already offers $live, which is newer than $version"
  read -r built print < dist/head
  if git rev-parse -q --verify "refs/tags/$tag" > /dev/null; then
    [ -z "$(git status --porcelain)" ] || fail "$tag exists but the tree has changes: commit or discard them"
    git merge-base --is-ancestor "$tag^{commit}" HEAD || fail "$tag is not part of main"
    [ "$(fingerprint "$built" "$tag^{commit}")" = "$print" ] || fail "$tag does not hold exactly the changes ./release.sh $version built dist/Origami.dmg with"
  else
    made=(latest.json "$log" "${crates[@]/%//Cargo.toml}" "${crates[@]/%//Cargo.lock}")
    extra=$(git status --porcelain | cut -c4- | grep -vxFf <(printf '%s\n' "${made[@]}") || true)
    [ -z "$extra" ] || fail "the tree has changes the build did not make: $extra"
    [ "$(fingerprint "$built")" = "$print" ] || fail "main or the tree has changed since ./release.sh $version built dist/Origami.dmg: undo those changes, or build it again"
    [ -z "$(git status --porcelain)" ] || run git commit -am "Release $version"
    run git tag -a "$tag" -m "Origami $version"
  fi
  run git push origin main
  run git push origin "$tag"
  if gh release view "$tag" > /dev/null 2>&1; then
    for file in dist/Origami.dmg "$source" "$dav1d"; do
      kept=$(gh release view "$tag" --json assets --jq ".assets[] | select(.name == \"${file##*/}\") | .digest")
      if [ -z "$kept" ]; then
        run gh release upload "$tag" "$file"
      else
        [ "$kept" = "sha256:$(shasum -a 256 "$file" | cut -d' ' -f1)" ] || fail "${file##*/} on the GitHub release $tag differs from $file: a published file is never replaced"
      fi
    done
  else
    run gh release create "$tag" dist/Origami.dmg "$source" "$dav1d" --verify-tag --title "Origami $version" --notes-file dist/notes.md
  fi
  if [ -n "$dry" ]; then
    echo "dry run: ./image.sh publish dist/Origami.dmg"
  else
    ./image.sh publish dist/Origami.dmg
  fi
  run docs/deploy.sh --allow-version-change
  exit
fi

git merge-base --is-ancestor origin/main HEAD || fail "main is behind GitHub: pull first"
[ -z "$(git status --porcelain)" ] || fail "commit or discard your changes first"
! git rev-parse -q --verify "refs/tags/$tag" > /dev/null || fail "$tag already exists"
[ -n "$heading" ] || fail "$log has no heading for this release: put the line \"## $version (not yet released)\" above the newest \"## \" heading, with this version's changes under it, and commit"
if [ -n "$adhoc" ]; then
  export SIGN_ID=
  echo "signing: ad-hoc, a test build that ./release.sh publish refuses"
else
  [ -n "${SIGN_ID:-}" ] && [ -n "${NOTARY_PROFILE:-}" ] || fail "set SIGN_ID to the Developer ID Application identity and NOTARY_PROFILE to the notarytool keychain profile, or pass --adhoc for a test build that cannot be published"
  security find-identity -v -p codesigning | grep -qF "$SIGN_ID" || fail "the keychain has no signing identity named by SIGN_ID"
  xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" > /dev/null || fail "notarytool cannot sign in with NOTARY_PROFILE"
  echo "signing: Developer ID, notarised"
fi
for crate in "${crates[@]}"; do
  cargo fmt --check --manifest-path "$crate/Cargo.toml"
done

echo "version: $(sed -n 's/^version = "\(.*\)"$/\1/p' origami-app/Cargo.toml | head -1) -> $version"
echo "changelog: $heading -> ## $version ($date)"
echo "commits GitHub does not have yet, which this release will push: $(git rev-list --count origin/main..HEAD)"
git log --format='  %h %an: %s' origin/main..HEAD
if [ -f .env ]; then
  echo "reports: .env is present, so this build asks people about usage and crash reports"
else
  echo "reports: no .env, so this build never asks about usage and crash reports"
fi

if [ -n "$dry" ]; then
  echo "dry run: would set the version in ${crates[*]/%//Cargo.toml} latest.json, retitle the changelog, test each crate, run ./bundle.sh and check the image"
  [ ! -f dist/Origami.dmg ] || echo "dry run: the image in dist now holds $(./image.sh check dist/Origami.dmg $adhoc) and passes the checks the new one must pass"
  exit
fi
for crate in "${crates[@]}"; do
  sed -i '' "1,/^version = /s/^version = \".*\"$/version = \"$version\"/" "$crate/Cargo.toml"
  sed -i '' -E "/^name = \"origami-(lang|engine|app)\"$/{n;s/^version = \".*\"$/version = \"$version\"/;}" "$crate/Cargo.lock"
done
sed -i '' "s/\"version\": \".*\"/\"version\": \"$version\"/" latest.json
sed -i '' "s/^## .* (not yet released)$/## $version ($date)/" "$log"
built=$(git rev-parse HEAD)
print=$(fingerprint HEAD)
rm -f dist/head
for crate in "${crates[@]}"; do
  cargo test --release --locked --manifest-path "$crate/Cargo.toml"
done
./bundle.sh
[ "$(./image.sh check dist/Origami.dmg $adhoc)" = "$version" ] || fail "dist/Origami.dmg fails ./image.sh check or does not hold $version"
awk -v h="## $version ($date)" '$0 == h { on = 1; next } /^## / { on = 0 } on' "$log" > dist/notes.md
[ -z "$adhoc" ] || printf '\nOrigami is not signed with an Apple Developer ID yet: the README says how to open it the first time.\n' >> dist/notes.md
printf '\nSHA-256 of Origami.dmg: %s\n' "$(shasum -a 256 dist/Origami.dmg | cut -d' ' -f1)" >> dist/notes.md
[ "$(git rev-parse HEAD) $(fingerprint HEAD)" = "$built $print" ] || fail "main or the tree changed while ./release.sh $version was building: discard the changes and build again"
echo "$built $print" > dist/head

cat <<EOF

dmg: $PWD/dist/Origami.dmg
ffmpeg source: $PWD/$source
dav1d source: $PWD/$dav1d

Check dist/notes.md and git diff. When this version should ship, run:

./release.sh publish $version
EOF
