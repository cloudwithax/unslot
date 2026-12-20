#!/bin/sh
# Builds a card image to flash to TF1: a BaseOS release for one model, with unslot already on its
# BASEOS partition (p7), so the device boots straight into unslot.
#
#   build.sh TARGET TREE OUT.img.zip      TARGET as BaseOS names models (rg34xxsp), TREE from
#                                         task dist:device
#
# BaseOS ships p7 small and, on first boot, grows it to fill the card and formats it FAT32 afresh,
# which would wipe anything an image put there. An image's p7 is ext4 instead, so a reset mid-write
# cannot corrupt it, and one script in the image's rootfs changes: expand-storage grows that ext4
# in place with resize2fs, which BaseOS lacks, so the image brings e2fsprogs' own, built for the
# device. BaseOS mounts p7 as ext4 by its own fallback once FAT and exFAT do not take. Everything
# else is BaseOS's release as published, and its own gptgrow grows p7 here, so its partition
# layout, which its A/B updates rely on, is what it wrote. Updates and slot cards are not
# touched: only a card flashed from an image is ext4. Needs curl, unzip, zip, cc, make,
# aarch64-linux-gnu-gcc, debugfs and mke2fs (e2fsprogs) and fakeroot; no root.
set -eu
# debugfs and mke2fs live in sbin, which Debian leaves off a user's PATH.
PATH="$PATH:/usr/sbin:/sbin"

TARGET="$1"
TREE="$2"
OUT="$3"
# BaseOS's latest release unless BASEOS_VERSION names one, as 1.5.4.
if [ -z "${BASEOS_VERSION:-}" ]; then
	latest="$(curl -fsSIL -o /dev/null -w '%{url_effective}' https://github.com/pvaibhav/BaseOS/releases/latest)"
	BASEOS_VERSION="${latest##*/v}"
	case "$BASEOS_VERSION" in
	[0-9]*.[0-9]*) ;;
	*) echo "no latest BaseOS release: '$latest'" >&2; exit 1 ;;
	esac
fi
CACHE="${IMAGE_CACHE:-$HOME/.cache/unslot-image}"
RELEASE="https://github.com/pvaibhav/BaseOS/releases/download/v$BASEOS_VERSION"
SECTOR=512

[ -f "$TREE/System/slot" ] || { echo "$TREE has no System/slot" >&2; exit 1; }
# FAT made every file executable; ext4 keeps the tree's modes, and Services/ports run these directly.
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
# Shipped per-system overlays for all three H700 panel sizes must be present in the image.
for size in 640x480 720x480 720x720; do
	[ -n "$(ls "$TREE/System/overlays/$size"/*/*.png 2>/dev/null)" ] || {
		echo "$TREE/System/overlays/$size has no overlays" >&2
		exit 1
	}
done
# wpa_cli runs this itself as the link comes and goes, to start DHCP.
[ -x "$TREE/System/slotwifi.sh" ] || { echo "$TREE/System/slotwifi.sh is not executable" >&2; exit 1; }
[ -x "$TREE/System/slotmiracast.sh" ] || { echo "$TREE/System/slotmiracast.sh is not executable" >&2; exit 1; }
mkdir -p "$CACHE"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT HUP INT TERM

# BaseOS's release, checked against its own checksums (SHA256SUMS before 1.6.0, or GitHub's
# release asset sha256 digest from 1.6.0 onwards).
zip="baseos-$TARGET-$BASEOS_VERSION.img.zip"
sum=""
if curl -fsSL -o "$CACHE/SHA256SUMS-$BASEOS_VERSION" "$RELEASE/SHA256SUMS" 2> /dev/null; then
	# Listed bare, or from 1.5.2 under the model's folder, as rg35xxh/baseos-rg35xxh-1.5.4.img.zip.
	sum="$(awk -v z="$zip" '{ n = split($2, p, "/"); if (p[n] == z || p[n] == "*" z) print $1 }' \
		"$CACHE/SHA256SUMS-$BASEOS_VERSION")"
elif command -v gh > /dev/null 2>&1; then
	sum="$(gh api "repos/pvaibhav/BaseOS/releases/tags/v$BASEOS_VERSION" \
		--jq ".assets[] | select(.name == \"$zip\") | .digest // empty" | sed 's/^sha256://')"
else
	sum="$(curl -fsSL "https://api.github.com/repos/pvaibhav/BaseOS/releases/tags/v$BASEOS_VERSION" |
		awk -v z="\"$zip\"" '
			$0 ~ "\"name\"[[:space:]]*:[[:space:]]*" z { found = 1; next }
			found && /"digest"[[:space:]]*:[[:space:]]*"sha256:/ {
				sub(/.*"sha256:/, ""); sub(/".*/, ""); print; exit
			}
			found && /"name"[[:space:]]*:/ { found = 0 }
		')"
fi
[ -n "$sum" ] || { echo "BaseOS $BASEOS_VERSION has no SHA-256 digest for $zip" >&2; exit 1; }
[ -f "$CACHE/$zip" ] || curl -fsSL -o "$CACHE/$zip" "$RELEASE/$zip"
echo "$sum  $CACHE/$zip" | sha256sum -c - > /dev/null
unzip -q -o "$CACHE/$zip" -d "$work"
img="$work/$(cd "$work" && ls ./*.img | head -n 1)"

# Where each partition is, from the GPT: start and end sectors by number.
part() {
	dd if="$img" bs=$SECTOR skip=2 count=2 status=none | od -An -v -tu8 -w128 |
		awk -v n="$1" 'NR == n { print $5, $6 }'
}
set -- $(part 5)
ROOT_START="$1" ROOT_END="$2"
set -- $(part 7)
DATA_START="$1"

# resize2fs for the device: e2fsprogs at the version of BaseOS's own e2fsck, static for aarch64.
E2FS_VERSION=1.47.2
E2FS_SHA256=08242e64ca0e8194d9c1caad49762b19209a06318199b63ce74ae4ef2d74e63c
resize2fs="$CACHE/resize2fs-$E2FS_VERSION"
if [ ! -f "$resize2fs" ]; then
	curl -fsSL --retry 3 --retry-all-errors --connect-timeout 20 -o "$work/e2fsprogs.tar.xz" \
		"https://www.kernel.org/pub/linux/kernel/people/tytso/e2fsprogs/v$E2FS_VERSION/e2fsprogs-$E2FS_VERSION.tar.xz" ||
		curl -fsSL --retry 3 --retry-all-errors --connect-timeout 20 -o "$work/e2fsprogs.tar.xz" \
			"https://mirrors.edge.kernel.org/pub/linux/kernel/people/tytso/e2fsprogs/v$E2FS_VERSION/e2fsprogs-$E2FS_VERSION.tar.xz"
	echo "$E2FS_SHA256  $work/e2fsprogs.tar.xz" | sha256sum -c - > /dev/null
	tar -xf "$work/e2fsprogs.tar.xz" -C "$work"
	(cd "$work/e2fsprogs-$E2FS_VERSION" &&
		./configure -q --host=aarch64-linux-gnu --disable-nls --disable-fuse2fs \
			--disable-e2initrd-helper --disable-uuidd --disable-defrag --disable-imager \
			LDFLAGS=-static > /dev/null &&
		make -s -j"$(nproc)" libs > /dev/null &&
		make -s -C resize resize2fs > /dev/null)
	aarch64-linux-gnu-strip -o "$resize2fs.new" "$work/e2fsprogs-$E2FS_VERSION/resize/resize2fs"
	mv "$resize2fs.new" "$resize2fs"
fi

# The rootfs: expand-storage grows p7's ext4 where BaseOS would format it.
dd if="$img" of="$work/rootfs" bs=$SECTOR skip="$ROOT_START" count=$((ROOT_END - ROOT_START + 1)) status=none
debugfs -R "dump /usr/sbin/expand-storage $work/expand-storage" "$work/rootfs" 2> /dev/null
# It grows p7 with gptgrow, bare before 1.5.4 and with its output kept from then, ahead of the
# FAT32 the patch takes the place of.
grep -q '/usr/sbin/gptgrow "\$DISK"' "$work/expand-storage" &&
	grep -q '^# Fresh empty FAT32 across' "$work/expand-storage" ||
	{ echo "BaseOS $BASEOS_VERSION's expand-storage has changed; check the patch" >&2; exit 1; }
cat > "$work/expand-ext4" <<'EOF'
# unslot: this card came with unslot on an ext4 p7, so grow that to fill the grown partition
# instead of formatting it. resize2fs wants a checked filesystem first.
/usr/sbin/e2fsck -fp "$CARD" >> "$LOG" 2>&1
if [ $? -ge 4 ]; then
	log "expand: e2fsck could not clean p7; leaving it at its first size"
	exit 1
fi
if ! /usr/sbin/resize2fs "$CARD" >> "$LOG" 2>&1; then
	log "expand: resize2fs failed; leaving p7 at its first size"
	exit 1
fi
log "storage expanded to fill the card"
EOF
awk -v tail="$work/expand-ext4" '
/^# Fresh empty FAT32 across/ { while ((getline l < tail) > 0) print l; exit }
{ print }
' "$work/expand-storage" > "$work/expand-storage.new"
debugfs -w -f - "$work/rootfs" > /dev/null 2>&1 <<EOF
rm /usr/sbin/expand-storage
write $work/expand-storage.new /usr/sbin/expand-storage
set_inode_field /usr/sbin/expand-storage mode 0100755
set_inode_field /usr/sbin/expand-storage uid 0
set_inode_field /usr/sbin/expand-storage gid 0
write $resize2fs /usr/sbin/resize2fs
set_inode_field /usr/sbin/resize2fs mode 0100755
set_inode_field /usr/sbin/resize2fs uid 0
set_inode_field /usr/sbin/resize2fs gid 0
EOF
debugfs -R "dump /usr/sbin/expand-storage $work/check" "$work/rootfs" 2> /dev/null
cmp -s "$work/check" "$work/expand-storage.new" || { echo "the rootfs did not take the patch" >&2; exit 1; }
debugfs -R "stat /usr/sbin/expand-storage" "$work/rootfs" 2> /dev/null | grep -q 'Mode:  0755' ||
	{ echo "expand-storage lost its mode" >&2; exit 1; }
debugfs -R "dump /usr/sbin/resize2fs $work/check" "$work/rootfs" 2> /dev/null
cmp -s "$work/check" "$resize2fs" || { echo "the rootfs did not take resize2fs" >&2; exit 1; }
dd if="$work/rootfs" of="$img" bs=$SECTOR seek="$ROOT_START" conv=notrunc status=none
debugfs -R "dump /usr/share/baseos/card-readme.txt $work/README.txt" "$work/rootfs" 2> /dev/null
debugfs -R "dump /usr/share/baseos/baseos.conf $work/baseos.conf" "$work/rootfs" 2> /dev/null

# p7 big enough for the tree with room to spare, grown by BaseOS's own gptgrow.
tree_mib=$(du -sm "$TREE" | cut -f1)
data_mib=$(((tree_mib + 256 + 255) / 256 * 256))
[ "$data_mib" -ge 512 ] || data_mib=512
curl -fsSL -o "$work/gptgrow.c" "https://raw.githubusercontent.com/pvaibhav/BaseOS/v$BASEOS_VERSION/tools/gptgrow.c"
cc -O2 -o "$work/gptgrow" "$work/gptgrow.c"
truncate -s $(((DATA_START + data_mib * 2048 + 4) * SECTOR)) "$img"
"$work/gptgrow" "$img" > /dev/null 2>&1 || true
set -- $(part 7)
[ "$1" = "$DATA_START" ] || { echo "p7 moved" >&2; exit 1; }
data_sectors=$(($2 - $1 + 1))
[ "$data_sectors" -ge $((data_mib * 2048)) ] || { echo "gptgrow did not grow p7" >&2; exit 1; }

# An ext4 named as BaseOS names p7, with the features BaseOS's kernel and e2fsck know, holding
# unslot and BaseOS's own notes, all root's as they would be on FAT.
mkdir "$work/p7"
cp -R "$TREE/." "$work/p7/"
cp "$work/README.txt" "$work/baseos.conf" "$work/p7/"
truncate -s $((data_sectors * SECTOR)) "$work/data"
fakeroot mke2fs -q -F -t ext4 -b 4096 -m 0 -L BASEOS \
	-O ^metadata_csum,^metadata_csum_seed,^64bit,^orphan_file -d "$work/p7" "$work/data"
e2fsck -fn "$work/data" > /dev/null 2>&1 || { echo "p7 does not check clean" >&2; exit 1; }
debugfs -R "stat /System/slot" "$work/data" 2> /dev/null | grep -q 'User:     0   Group:     0' ||
	{ echo "p7's files are not root's" >&2; exit 1; }
dd if="$work/data" of="$img" bs=$SECTOR seek="$DATA_START" conv=notrunc status=none

# BaseOS's gptgrow sees a laid-out card, as it will on a card the image's size.
if "$work/gptgrow" "$img" > /dev/null 2>&1; then
	echo "gptgrow would grow the finished image again" >&2
	exit 1
fi

mkdir -p "$(dirname "$OUT")"
# Where OUT is from here, before zip runs in $work, which a relative OUT would land in and the
# trap would then delete.
out="$(cd "$(dirname "$OUT")" && pwd)/$(basename "$OUT")"
name="$(basename "$OUT" .zip)"
mv "$img" "$work/$name"
rm -f "$out"
# zip's default level: -9 takes more than twice as long for an image a quarter percent smaller.
(cd "$work" && zip -q -6 "$out" "$name")
echo "$OUT: BaseOS $BASEOS_VERSION for $TARGET with unslot $(cat "$TREE/System/version") on a ${data_mib} MiB BASEOS partition"
