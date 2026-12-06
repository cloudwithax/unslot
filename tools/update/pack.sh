#!/bin/sh
# Builds an update pack from a device tree (task dist:device): a zip that BaseOS installs at
# boot when it is at the card's root as MinUI.zip. It replaces System/ and nothing else, so it
# updates unslot, or turns a card running slot into one running unslot.
#
#   pack.sh TREE OUT.zip [CHIP]
#
# CHIP, h700 unless given, is the chip the tree was built for; the pack installs only there.
set -eu

TREE="$1"
OUT="$2"
CHIP="${3:-h700}"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"

[ -f "$TREE/System/slot" ] || { echo "$TREE has no System/slot" >&2; exit 1; }
[ -s "$TREE/System/version" ] || { echo "$TREE has no System/version" >&2; exit 1; }
version="$(cat "$TREE/System/version")"
# FAT makes every file executable, but a flashed image's ext4 keeps the zip's modes, and Services
# runs these directly, as launch_frontend.sh does bash and ports do the rest.
for bin in services/syncthing services/tailscaled services/wireguard-go services/samba/bin/smbd \
	services/samba/bin/smbpasswd bin/bash bin/zip bin/unzip bin/patch bin/zstd bin/unzstd bin/xz \
	bin/make bin/patchelf bin/jq bin/lscpu bin/cabextract bin/mpg123 bin/oggdec bin/rsync bin/file \
	bin/python3 bin/python bin/7z bin/7za bin/xdelta3 bin/umount \
	libexec/jq libexec/lscpu libexec/cabextract libexec/mpg123 libexec/oggdec libexec/rsync libexec/file \
	python3/bin/python3.10 \
	PortMaster/gptokeyb PortMaster/gptokeyb2 PortMaster/gptokeyb.armhf PortMaster/gptokeyb2.armhf \
	PortMaster/portmsg.aarch64 PortMaster/sdl2imgshow.aarch64 PortMaster/sdl2imgshow.armhf \
	PortMaster/harbourmaster PortMaster/7zzs.aarch64 PortMaster/7zzs.armhf \
	PortMaster/innoextract.aarch64 PortMaster/xdelta3 PortMaster/xdelta3.armhf \
	PortMaster/astcenc.aarch64 PortMaster/sdl_resolution.aarch64 \
	PortMaster/runtimes/love_11.5/love.aarch64 pico8/bin/wget; do
	f="$TREE/System/$bin"
	[ ! -e "$f" ] || [ -x "$f" ] || { echo "$f is not executable" >&2; exit 1; }
done
# wpa_cli runs this itself as the link comes and goes, to start DHCP.
[ -x "$TREE/System/slotwifi.sh" ] || { echo "$TREE/System/slotwifi.sh is not executable" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT HUP INT TERM
pack="$stage/.tmp_update/unslot"
mkdir -p "$pack"
cp -R "$TREE/System" "$pack/System"
{
	echo "format=unslot-update/1"
	echo "target=$CHIP"
	echo "version=$version"
	echo "build=$(git -C "$REPO" rev-parse --short HEAD 2>/dev/null || echo unknown)"
} > "$pack/manifest"
(cd "$pack" && find System -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum "$f"; done) \
	> "$pack/System.sha256"
cp "$REPO/card/update/install.sh" "$stage/.tmp_update/$CHIP.sh"

mkdir -p "$(dirname "$OUT")"
out="$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"
rm -f "$out"
# The installer goes in last: BaseOS unzips in order, so once it is on the card the rest is.
(cd "$stage" && zip -qrX "$out" .tmp_update/unslot && zip -qX "$out" ".tmp_update/$CHIP.sh")
echo "$out: unslot $version"
