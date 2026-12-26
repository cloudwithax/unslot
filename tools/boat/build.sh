#!/bin/sh
# Builds slot for the H700 in a Boat sandbox with the device-dev profile and brings it back to
# target-device/device-dev/slot (task build:boat). For trying a change on a handheld: releases
# are built by tools/release/local.sh.
#
# Uses the sandbox named unslot-build, resumed if it is stopped and made if there is none. It is
# billed while it runs, so it is left up only BOAT_IDLE seconds (default 600) after the build;
# its disk, and so the build cache, outlives the stop. The working tree is sent as it is, less
# what git ignores. No key is sent, so the build has no ScreenScraper developer id.
set -eu
cd "$(dirname "$0")/../.."
NAME=unslot-build
BIN=aarch64-unknown-linux-gnu/device-dev/slot
OUT=target-device/device-dev

die() { echo "boat: $*" >&2; exit 1; }
for t in boat jq rsync; do command -v "$t" > /dev/null || die "needs $t"; done

box=$(boat list --filter rspt --json < /dev/null |
	jq -r --arg n "$NAME" '[.sandboxes[] | select(.name == $n)][0] // empty | "\(.id) \(.state)"')
id=${box%% *}
case "${box#* }" in
	"") id=$(boat new --personal --name "$NAME" --ttl 3600 --json < /dev/null |
		jq -r 'select(.event == "ready") | .id') ;;
	stop*) boat resume "$id" --ttl 3600 --json < /dev/null > /dev/null ;;
	*) boat extend "$id" --ttl 3600 --json < /dev/null > /dev/null ;;
esac
[ -n "$id" ] || die "no sandbox"
trap 'boat extend "$id" --ttl "${BOAT_IDLE:-600}" --json < /dev/null > /dev/null ||
	echo "boat: could not shorten $id; boat stop $id" >&2' EXIT
echo "boat: $id"

# By content and without times: what changed is new to cargo there, and nothing else is.
rsync -rlpcz --delete --exclude=/.git --exclude=/.claude --filter=':- .gitignore' \
	-e 'boat ssh' ./ "$id:unslot/"

boat ssh "$id" "set -eu; cd unslot
export PATH=\$HOME/.cargo/bin:\$HOME/.local/bin:/usr/local/cargo/bin:\$PATH
python3 -m ziglang version > /dev/null 2>&1 ||
	python3 -m pip install --user --break-system-packages -q ziglang==0.17.1
command -v cargo-zigbuild > /dev/null || cargo install --locked cargo-zigbuild@0.24.1
rustup target add aarch64-unknown-linux-gnu 2> /dev/null
${UNSLOT_DEV:+export UNSLOT_DEV=1}
cargo zigbuild --profile device-dev --target aarch64-unknown-linux-gnu.2.31 \
	--target-dir target-device -p slot --no-default-features --features device" < /dev/null

mkdir -p "$OUT"
rsync -tz -e 'boat ssh' "$id:unslot/target-device/$BIN" "$OUT/slot"
file "$OUT/slot" | grep -q aarch64 || die "$OUT/slot is not an aarch64 binary"
echo "built $OUT/slot"
