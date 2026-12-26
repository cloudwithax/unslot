#!/bin/sh
# Fetches what PortMaster's ports need to run from unslot into OUT (vendor/portmaster), each
# pinned and checked:
#
#   PortMaster/        PortMaster's runtime from its release, the parts a port's script uses:
#                      device_info.txt, funcs.txt and PortMasterDialog.txt, which control.txt
#                      sources; gptokeyb and gptokeyb2 (aarch64 + armhf), which turn the pad into
#                      keys; libinterpose (aarch64 + armhf), which gptokeyb2 preloads; portmsg and
#                      sdl2imgshow, which show messages and splashes; SDL's controller database;
#                      PortMaster's version; the tools ports unpack and patch their games with
#                      (7-Zip, innoextract, xdelta3, astcenc, sdl_resolution, tasksetter,
#                      libgl_default.txt and Cairo-free libtheoradec); utils/, its patcher and
#                      splash; and runtimes/love_11.5, the LÖVE they run on (with PortMaster's
#                      clean libtheoradec beside liblove so a port's Debian libtheoradec cannot
#                      shadow it). Not its GUI, nor the runtimes it downloads, which slot fetches
#                      when a port wants one (crates/slot/src/port_runtime.rs).
#   PortMaster/libs.aarch64/
#   PortMaster/libs.armhf/
#                      Standard Ubuntu 22.04 (plus 20.04 OpenSSL 1.1 & libffi7) shared libraries
#                      that major Linux handheld distributions ship and BaseOS lacks, for both
#                      64-bit aarch64 and 32-bit armhf ports, pinned in packages.tsv.
#   bin/, libexec/, share/, python3/
#                      CLI tools and Python 3.10 (with zipped stdlib for FAT32) that port scripts
#                      and patchers expect (bash, zip, unzip, python3, patch, jq, file, zstd, xz,
#                      make, lscpu, patchelf, cabextract, mpg123, oggdec, rsync).
#   licenses/          PortMaster's MIT licence and those of what ships from it, and Ubuntu's
#                      copyright files for every package in packages.tsv.
#   portmaster.manifest
#                      where each file came from and its sha256.
#
# Nothing is compiled: this runs on any host with curl, unzip, zip, ar, tar, xz and zstd.
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-vendor/portmaster}"
PACKAGES="$HERE/packages.tsv"
PM_TAG=2026.11.12-1059
PM_SHA=631adf14de9f08cd9974da23eb50dc6ca9ad836e89d0ebefe5079c0e567f6346
PM_LICENSE_SHA=ad472b77840ebffc06dae38a37ae6f65aea14401920cc9e168782bfd11d4f62b
UBUNTU="http://ports.ubuntu.com/ubuntu-ports"
CACHE="${PORTMASTER_CACHE:-$HOME/.cache/unslot-portmaster}"

rm -rf "$OUT"
mkdir -p "$OUT/PortMaster/libs.aarch64" "$OUT/PortMaster/libs.armhf" \
	"$OUT/bin" "$OUT/libexec" "$OUT/share/misc" \
	"$OUT/python3/bin" "$OUT/python3/lib/python3.10/lib-dynload" \
	"$OUT/licenses" "$CACHE"
OUT="$(cd "$OUT" && pwd)"
CACHE="$(cd "$CACHE" && pwd)"
manifest="$OUT/portmaster.manifest.new"
: > "$manifest"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

note() {
	echo "$1 $(sha256sum "$2" | cut -d' ' -f1) $3" >> "$manifest"
}

# fetch URL SHA FILE: FILE, downloaded once into the cache and checked.
fetch() {
	if [ ! -f "$CACHE/$3" ] || [ "$(sha256sum "$CACHE/$3" | cut -d' ' -f1)" != "$2" ]; then
		curl -fsSL --retry 3 --connect-timeout 20 -o "$CACHE/$3.part.$$" "$1"
		mv "$CACHE/$3.part.$$" "$CACHE/$3"
	fi
	[ "$(sha256sum "$CACHE/$3" | cut -d' ' -f1)" = "$2" ] || { echo "$3 is not what was pinned" >&2; exit 1; }
}

# PortMaster's runtime, out of its release.
release="https://github.com/PortsMaster/PortMaster-GUI/releases/download/$PM_TAG"
fetch "$release/PortMaster.zip" "$PM_SHA" "PortMaster-$PM_TAG.zip"
unzip -q "$CACHE/PortMaster-$PM_TAG.zip" -d "$tmp"
pm="$tmp/PortMaster"
for f in device_info.txt funcs.txt PortMasterDialog.txt gamecontrollerdb.txt version \
	gptokeyb gptokeyb2 gptokeyb.armhf gptokeyb2.armhf \
	libinterpose.aarch64.so libinterpose.armhf.so \
	portmsg.aarch64 sdl2imgshow.aarch64 sdl2imgshow.armhf \
	7zzs.aarch64 7zzs.armhf innoextract.aarch64 xdelta3 xdelta3.armhf astcenc.aarch64 \
	sdl_resolution.aarch64 tasksetter libgl_default.txt libs.aarch64/libtheoradec.so.1 \
	runtimes/love_11.5/love.txt runtimes/love_11.5/love.aarch64 \
	runtimes/love_11.5/libs.aarch64/liblove-11.5.so runtimes/love_11.5/libs.aarch64/libluajit-5.1.so.2 \
	runtimes/love_11.5/libs.aarch64/libmodplug.so.1 runtimes/love_11.5/libs.aarch64/libogg.so.0; do
	mkdir -p "$(dirname "$OUT/PortMaster/$f")"
	cp "$pm/$f" "$OUT/PortMaster/$f"
	note "PortMaster/$f" "$OUT/PortMaster/$f" "$release/PortMaster.zip"
done
# Also place PortMaster's Cairo-free libtheoradec.so.1 directly inside LÖVE's own libs.aarch64
# directory so love.aarch64 binds to it ahead of any port's Debian-built libtheoradec.so.1.
cp "$pm/libs.aarch64/libtheoradec.so.1" "$OUT/PortMaster/runtimes/love_11.5/libs.aarch64/libtheoradec.so.1"
note "PortMaster/runtimes/love_11.5/libs.aarch64/libtheoradec.so.1" \
	"$OUT/PortMaster/runtimes/love_11.5/libs.aarch64/libtheoradec.so.1" "$release/PortMaster.zip"

cp -R "$pm/utils" "$OUT/PortMaster/utils"
(cd "$OUT" && find PortMaster/utils -type f | LC_ALL=C sort) | while read -r f; do
	note "$f" "$OUT/$f" "$release/PortMaster.zip"
done
for f in gptokeyb gptokeyb2 portmsg.aarch64 sdl2imgshow.aarch64 7zzs.aarch64 innoextract.aarch64 \
	xdelta3 astcenc.aarch64 sdl_resolution.aarch64 runtimes/love_11.5/love.aarch64; do
	chmod 755 "$OUT/PortMaster/$f"
	file "$OUT/PortMaster/$f" | grep -q aarch64
done
for f in gptokeyb.armhf gptokeyb2.armhf sdl2imgshow.armhf 7zzs.armhf xdelta3.armhf; do
	chmod 755 "$OUT/PortMaster/$f"
	file "$OUT/PortMaster/$f" | grep -q 'ARM, EABI5'
done
for f in libinterpose.aarch64.so libs.aarch64/libtheoradec.so.1 \
	runtimes/love_11.5/libs.aarch64/liblove-11.5.so \
	runtimes/love_11.5/libs.aarch64/libtheoradec.so.1; do
	file "$OUT/PortMaster/$f" | grep -q aarch64
done
file "$OUT/PortMaster/libinterpose.armhf.so" | grep -q 'ARM, EABI5'

# gptokeyb and gptokeyb2 are GPL-2.0, built by PortMaster from these; portmsg is MIT, with its
# font under the OFL.
echo "source PortMaster/gptokeyb https://github.com/PortsMaster/gptokeyb" >> "$manifest"
echo "source PortMaster/gptokeyb2 https://github.com/PortsMaster/gptokeyb2" >> "$manifest"
for f in gptokeyb gptokeyb2 portmsg portmsg-sans 7zzs innoextract xdelta3 astcenc libtheora \
	love luajit libmodplug libogg peaberry-otf aeromatics; do
	cp "$pm/licenses/LICENSE-$f.txt" "$OUT/licenses/portmaster-$f-LICENSE.txt"
done
fetch "https://raw.githubusercontent.com/PortsMaster/PortMaster-GUI/$PM_TAG/LICENSE" "$PM_LICENSE_SHA" "PortMaster-$PM_TAG-LICENSE"
cp "$CACHE/PortMaster-$PM_TAG-LICENSE" "$OUT/licenses/portmaster-MIT.txt"

# Prefetch all pinned Ubuntu .debs in parallel into CACHE and verify their sha256s.
awk -F '\t' '!/^#/ && NF >= 7 { print $6 "\t" $5 }' "$PACKAGES" |
	xargs -P 8 -n 2 sh -c '
		cache="$1"; base="$2"; rel="$3"; sha="$4"; bn="$(basename "$rel")"
		if [ ! -f "$cache/$bn" ] || [ "$(sha256sum "$cache/$bn" | cut -d" " -f1)" != "$sha" ]; then
			curl -fsSL --retry 3 --connect-timeout 20 -o "$cache/$bn.part.$$" "$base/$rel"
			mv "$cache/$bn.part.$$" "$cache/$bn"
		fi
		got="$(sha256sum "$cache/$bn" | cut -d" " -f1)"
		[ "$got" = "$sha" ] || { echo "$bn sha256 mismatch: $got != $sha" >&2; exit 1; }
	' _ "$CACHE" "$UBUNTU"

# unpack_deb DEB DIR: extracts data.tar.{zst,xz,gz} from a cached .deb into DIR.
unpack_deb() {
	rm -rf "$2"
	mkdir -p "$2"
	data="$(ar t "$1" | grep '^data\.tar\.')"
	(
		cd "$2"
		ar x "$1" "$data"
		case "$data" in
		*.zst) tar --zstd -xf "$data" ;;
		*.xz) tar -xJf "$data" ;;
		*.gz) tar -xzf "$data" ;;
		*) tar -xf "$data" ;;
		esac
	)
}

# copy_copyright DIR PKG: keeps one Ubuntu copyright file per package name.
copy_copyright() {
	case "$2" in
	bash-static) cname="bash-copyright.txt" ;;
	*) cname="$2-copyright.txt" ;;
	esac
	[ -f "$OUT/licenses/$cname" ] && return 0
	if [ -f "$1/usr/share/doc/$2/copyright" ]; then
		cp "$1/usr/share/doc/$2/copyright" "$OUT/licenses/$cname"
	else
		found="$(find "$1/usr/share/doc" -name copyright 2>/dev/null | head -n 1 || true)"
		if [ -n "$found" ]; then
			cp "$found" "$OUT/licenses/$cname"
		fi
	fi
}

# write_wrapper PATH BODY: creates an executable shell wrapper and notes it.
write_wrapper() {
	printf '%s\n' "$2" > "$1"
	chmod 755 "$1"
	note "${1#"$OUT"/}" "$1" "unslot:tools/portmaster/fetch.sh"
}

pystage="$tmp/pystage"
mkdir -p "$pystage"
pyver=""

while IFS="$(printf '\t')" read -r arch role pkg ver sha deb_path spec; do
	case "$arch" in '' | '#'*) continue ;; esac
	bn="$(basename "$deb_path")"
	src_pkg="$(basename "$(dirname "$deb_path")")"
	src_url="https://launchpad.net/ubuntu/+source/$src_pkg/$ver"
	u="$tmp/deb"
	unpack_deb "$CACHE/$bn" "$u"
	copy_copyright "$u" "$pkg"

	case "$role" in
	lib)
		if [ "$arch" = arm64 ]; then
			libdir="PortMaster/libs.aarch64"
			arch_pat="aarch64"
		else
			libdir="PortMaster/libs.armhf"
			arch_pat="ARM, EABI5"
		fi
		old_ifs="$IFS"
		IFS=','
		for item in $spec; do
			IFS="$old_ifs"
			case "$item" in
			*=*)
				src_name="${item%%=*}"
				dst_name="${item#*=}"
				;;
			*)
				src_name="$item"
				dst_name="$item"
				;;
			esac
			# In a set order, as find's own is the disk's. libvpx's armhf package has a NEON
			# build beside its plain one, and every handheld here has NEON.
			found="$(find "$u" \( -type f -o -type l \) -name "$src_name" \
				! -path '*/gio/*' ! -path '*/gdk-pixbuf*' ! -path '*/pango/*' \
				! -path '*/krb5/plugins/*' ! -path '*/sasl2/*' ! -path '*/jack/*' \
				! -path '*/ao/*' ! -path '*/libdecor/*' ! -path '*/audit/*' \
				! -path '*/pkcs11/*' ! -path '*/gconv/*' | LC_ALL=C sort |
				awk 'NR == 1 { f = $0 } /\/neon\// && !n { n = $0 } END { print n ? n : f }')"
			[ -n "$found" ] || { echo "missing $src_name in $bn" >&2; exit 1; }
			cp -L "$found" "$OUT/$libdir/$dst_name"
			file "$OUT/$libdir/$dst_name" | grep -q "$arch_pat"
			note "$libdir/$dst_name" "$OUT/$libdir/$dst_name" "$src_url"
		done
		IFS="$old_ifs"
		;;
	bin)
		src_rel="${spec%%=*}"
		dst_name="${spec#*=}"
		cp -L "$u/$src_rel" "$OUT/bin/$dst_name"
		chmod 755 "$OUT/bin/$dst_name"
		if [ "$dst_name" = bash ]; then
			file "$OUT/bin/$dst_name" | grep -q 'aarch64.*statically linked'
		else
			file "$OUT/bin/$dst_name" | grep -q aarch64
		fi
		note "bin/$dst_name" "$OUT/bin/$dst_name" "$src_url"
		;;
	libexec)
		src_rel="${spec%%=*}"
		dst_name="${spec#*=}"
		cp -L "$u/$src_rel" "$OUT/libexec/$dst_name"
		chmod 755 "$OUT/libexec/$dst_name"
		file "$OUT/libexec/$dst_name" | grep -q aarch64
		note "libexec/$dst_name" "$OUT/libexec/$dst_name" "$src_url"
		write_wrapper "$OUT/bin/$dst_name" "#!/bin/sh
HERE=\"\$(cd \"\$(dirname \"\$0\")\" && pwd)\"
SYS=\"\$(dirname \"\$HERE\")\"
export LD_LIBRARY_PATH=\"\${LD_LIBRARY_PATH:+\$LD_LIBRARY_PATH:}\$SYS/PortMaster/libs.aarch64\"
exec \"\$SYS/libexec/$dst_name\" \"\$@\""
		;;
	file)
		src_rel="${spec%%=*}"
		dst_name="${spec#*=}"
		cp -L "$u/$src_rel" "$OUT/libexec/$dst_name"
		chmod 755 "$OUT/libexec/$dst_name"
		file "$OUT/libexec/$dst_name" | grep -q aarch64
		note "libexec/$dst_name" "$OUT/libexec/$dst_name" "$src_url"
		write_wrapper "$OUT/bin/$dst_name" '#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
SYS="$(dirname "$HERE")"
export MAGIC="$SYS/share/misc/magic.mgc"
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$SYS/PortMaster/libs.aarch64"
exec "$SYS/libexec/file" "$@"'
		;;
	magic)
		src_rel="${spec%%=*}"
		dst_name="${spec#*=}"
		found="$u/$src_rel"
		[ -f "$found" ] || found="$(find "$u" -name magic.mgc | head -n 1)"
		[ -n "$found" ] || { echo "missing magic.mgc in $bn" >&2; exit 1; }
		cp -L "$found" "$OUT/share/misc/$dst_name"
		note "share/misc/$dst_name" "$OUT/share/misc/$dst_name" "$src_url"
		;;
	python)
		pyver="$ver"
		if [ "$spec" = "stdlib" ]; then
			cp -R "$u/usr/lib/python3.10/." "$pystage/"
		else
			cp -L "$u/$spec" "$OUT/python3/bin/python3.10"
			chmod 755 "$OUT/python3/bin/python3.10"
			file "$OUT/python3/bin/python3.10" | grep -q aarch64
			note "python3/bin/python3.10" "$OUT/python3/bin/python3.10" "$src_url"
		fi
		;;
	*)
		echo "unknown role $role" >&2
		exit 1
		;;
	esac
done < "$PACKAGES"

# Pack Python 3.10 stdlib: C extensions go in lib-dynload/ and pure-Python modules into a single
# python310.zip so FAT32 cards and System.sha256 do not carry thousands of tiny .py files.
py_src_url="https://launchpad.net/ubuntu/+source/python3.10/$pyver"
if [ -d "$pystage/lib-dynload" ]; then
	for so in "$pystage/lib-dynload"/*.so; do
		[ -f "$so" ] || continue
		bn="$(basename "$so")"
		cp -L "$so" "$OUT/python3/lib/python3.10/lib-dynload/$bn"
		file "$OUT/python3/lib/python3.10/lib-dynload/$bn" | grep -q aarch64
		note "python3/lib/python3.10/lib-dynload/$bn" \
			"$OUT/python3/lib/python3.10/lib-dynload/$bn" "$py_src_url"
	done
fi
rm -rf "$pystage/lib-dynload" "$pystage/test" "$pystage/idlelib" "$pystage/tkinter" \
	"$pystage/turtledemo" "$pystage/ensurepip" "$pystage/lib2to3/tests" \
	"$pystage/unittest/test" "$pystage/ctypes/test" "$pystage/distutils/tests" \
	"$pystage/sqlite3/test"
find "$pystage" -name '__pycache__' -exec rm -rf {} + 2>/dev/null || true
find "$pystage" -name '*.pyc' -delete 2>/dev/null || true
# Zip with fixed timestamps via -X for clean reproducibility.
(cd "$pystage" && zip -qrX "$OUT/python3/lib/python310.zip" .)
note "python3/lib/python310.zip" "$OUT/python3/lib/python310.zip" "$py_src_url"

py_wrapper='#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
SYS="$(dirname "$HERE")"
export PYTHONHOME="$SYS/python3"
export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$SYS/PortMaster/libs.aarch64"
exec "$SYS/python3/bin/python3.10" "$@"'
write_wrapper "$OUT/bin/python3" "$py_wrapper"
write_wrapper "$OUT/bin/python" "$py_wrapper"

# Convenience wrappers so scripts invoking 7z/7za/xdelta3/unzstd via PATH find them too.
write_wrapper "$OUT/bin/7z" '#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
exec "$(dirname "$HERE")/PortMaster/7zzs.aarch64" "$@"'
write_wrapper "$OUT/bin/7za" '#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
exec "$(dirname "$HERE")/PortMaster/7zzs.aarch64" "$@"'
write_wrapper "$OUT/bin/xdelta3" '#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
exec "$(dirname "$HERE")/PortMaster/xdelta3" "$@"'
write_wrapper "$OUT/bin/unzstd" '#!/bin/sh
HERE="$(cd "$(dirname "$0")" && pwd)"
exec "$HERE/zstd" -d "$@"'

mv "$manifest" "$OUT/portmaster.manifest"
n64="$(ls -1 "$OUT/PortMaster/libs.aarch64" | wc -l | tr -d ' ')"
n32="$(ls -1 "$OUT/PortMaster/libs.armhf" | wc -l | tr -d ' ')"
echo "vendored PortMaster $PM_TAG ($n64 arm64 libs, $n32 armhf libs, python $pyver and CLI tools) into $OUT"
