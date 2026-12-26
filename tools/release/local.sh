#!/bin/sh
# Builds a release on this machine and publishes it as a draft, as the release workflow did on
# GitHub's runners: local.sh vX.Y.Z (task release:local VERSION=vX.Y.Z).
#
# The H700 card (slot cross-compiled, the rest from vendor/, each piece rebuilt only when its
# pin moved), the A133P card on the a133p-cores prerelease, both signed packs and SHA256SUMS over
# them, all in dist-release/<version>. Then the tag, made at HEAD if it is not there yet, is
# pushed and the draft release made with .github/release-notes.md, and the images workflow is
# started to add a card image for every BaseOS model: eleven built side by side on GitHub's
# runners beat this disk at it, and are not uploaded from here. The release stays a draft until
# the pack has been checked on a handheld.
#
# Needs UNSLOT_PAK_KEY, the release key's seed, and UNSLOT_SS_DEVID and UNSLOT_SS_DEVPASSWORD,
# ScreenScraper's developer id, taken from ~/.config/unslot (pak-signing.seed and ss.env) when
# they are not set. They live only on this machine and are never to go to GitHub. PUBLISH=0 builds it all and stops before the tag, with the packs
# left unsigned unless the key is there.
set -eu

TAG="${1:?usage: local.sh vX.Y.Z}"
REPO="cloudwithax/unslot"
PUBLISH="${PUBLISH:-1}"
cd "$(dirname "$0")/../.."
KEYS="$HOME/.config/unslot"
# A release is never a development build.
unset UNSLOT_DEV
[ -n "${UNSLOT_PAK_KEY:-}" ] || [ ! -f "$KEYS/pak-signing.seed" ] ||
	export UNSLOT_PAK_KEY="$(cat "$KEYS/pak-signing.seed")"
[ -n "${UNSLOT_SS_DEVID:-}" ] || [ ! -f "$KEYS/ss.env" ] || . "$KEYS/ss.env"

die() { echo "release: $*" >&2; exit 1; }
step() { echo "== $(date +%T) $*"; }
# Signs update zip $1 as pack $2, which is what unslot installs.
sign() {
	[ -n "${UNSLOT_PAK_KEY:-}" ] || { echo "no UNSLOT_PAK_KEY, so no $2"; return; }
	cargo run -q --release -p slot --no-default-features --example make_pak -- "$W/$1" "$TAG" "$W/$2"
}

echo "$TAG" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || die "$TAG is not vX.Y.Z"
if [ "$PUBLISH" != 0 ]; then
	for k in UNSLOT_PAK_KEY UNSLOT_SS_DEVID UNSLOT_SS_DEVPASSWORD; do
		eval "[ -n \"\${$k:-}\" ]" || die "$k is not set"
	done
	# What ships is what is committed, and what the tag says it is.
	git diff --quiet HEAD -- || die "the tree has uncommitted changes"
	[ -z "$(git ls-files --others --exclude-standard | grep -v '^\.claude/')" ] ||
		die "the tree has untracked files"
	# Push main first so GitHub's workflows on origin/main match HEAD before the tag lands.
	[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main 2>/dev/null || true)" ] ||
		die "HEAD is not pushed to origin/main; git push origin main first"
	if git rev-parse -q --verify "refs/tags/$TAG" > /dev/null; then
		[ "$(git rev-parse "$TAG^{commit}")" = "$(git rev-parse HEAD)" ] || die "$TAG is not HEAD"
	fi
	! gh release view "$TAG" --repo "$REPO" > /dev/null 2>&1 || die "$REPO has $TAG already"
fi

W="dist-release/$TAG"
H="$W/unslot-$TAG"
A="$W/unslot-$TAG-a133p"
rm -rf "$W"
mkdir -p "$W"

step "H700 card"
task dist:device OUT="$H" VERSION="$TAG"
sh tools/release/check-h700.sh "$H" "$TAG"
(cd "$W" && zip -qry "unslot-$TAG-h700.zip" "unslot-$TAG")
sh tools/update/pack.sh "$H" "$W/MinUI.zip"
sign MinUI.zip "unslot-$TAG.pak"

step "A133P card"
gh release download a133p-cores --repo "$REPO" --dir "$W" \
	--pattern 'a133p-cores.tar.gz' --pattern 'a133p-cores.tar.gz.sha256'
(cd "$W" && sha256sum -c a133p-cores.tar.gz.sha256)
mkdir -p target-a133p
tar -xzf "$W/a133p-cores.tar.gz" -C target-a133p
sh tools/a133p/shims.sh
task dist:a133p FROM="$H" OUT="$A" VERSION="$TAG"
sh tools/a133p/check-card.sh "$A" "$TAG"
(cd "$W" && zip -qry "unslot-$TAG-a133p.zip" "unslot-$TAG-a133p")
sh tools/update/pack.sh "$A" "$W/MinUI-a133p.zip" a133p
sign MinUI-a133p.zip "unslot-$TAG-a133p.pak"
tools/target-cap/target-cap.sh

# What the release has, in the order the release workflow listed it, and one manifest for it all.
assets=""
for f in "unslot-$TAG-h700.zip" "unslot-$TAG.pak" MinUI.zip "unslot-$TAG-a133p.zip" \
	"unslot-$TAG-a133p.pak"; do
	[ ! -f "$W/$f" ] || assets="$assets $f"
done
(cd "$W" && sha256sum $assets > SHA256SUMS)
sed "s/\$TAG/$TAG/g" .github/release-notes.md > "$W/notes.md"

if [ "$PUBLISH" = 0 ]; then
	step "built in $W; PUBLISH=0, so no tag and no release"
	exit 0
fi
step "publishing $TAG to $REPO"
git rev-parse -q --verify "refs/tags/$TAG" > /dev/null || git tag -a "$TAG" -m "$TAG"
git push origin "refs/tags/$TAG"
(cd "$W" && gh release create "$TAG" $assets SHA256SUMS \
	--repo "$REPO" --title "$TAG" --notes-file notes.md --draft --verify-tag)
gh workflow run images.yml --repo "$REPO" -f tag="$TAG"
step "draft $TAG is up and its card images are building: gh run watch --repo $REPO"
echo "   check its pack on a handheld, then publish it on GitHub"
