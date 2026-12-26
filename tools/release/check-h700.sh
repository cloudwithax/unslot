#!/bin/sh
# Checks an H700 card tree from `task dist:device` before it ships: check-h700.sh OUT VERSION.
# Run by both the release workflow and tools/release/local.sh.
set -eu
out="$1"
version="$2"

file "$out/System/slot" | grep -q aarch64
test "$(cat "$out/System/version")" = "$version"
file "$out/System/mgba_libretro.so" | grep -q aarch64
file "$out/System/gpsp_libretro.so" | grep -q aarch64
for so in "$out"/System/*_libretro.so; do
  file "$so" | grep -q aarch64
done
test "$(ls "$out"/System/*_libretro.so | wc -l)" -ge 47
# BaseOS is built on Ubuntu 22.04 (glibc 2.35, GCC 11/12 libstdc++ GLIBCXX_3.4.30);
# nothing slot or its emulators run on may require newer symbols.
newest() {
  { objdump -T "$1" 2>/dev/null | grep -o "$2_[0-9.]*" || true; } |
    sed "s/$2_//" | sort -uV | tail -n 1
}
fits() { [ -z "$1" ] || [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$2" ]; }
for f in "$out"/System/slot "$out"/System/*_libretro.so "$out"/System/libslotcast.so \
  "$out"/System/lib/*.so* "$out"/System/drastic/drastic "$out"/System/drastic/libs/*.so* \
  "$out"/System/ppsspp/PPSSPPSDL "$out"/System/ppsspp/libs/*.so* \
  "$out"/System/browser/unslot-browser "$out"/System/browser/libs/*.so* \
  "$out"/System/pico8/*.so "$out"/System/bin/mutool "$out"/System/bin/ffmpeg; do
  test -f "$f"
  v="$(newest "$f" GLIBC)"
  fits "$v" 2.35 || { echo "$f needs glibc $v, newer than BaseOS's 2.35" >&2; exit 1; }
  vx="$(newest "$f" GLIBCXX)"
  fits "$vx" 3.4.30 || { echo "$f needs GLIBCXX $vx, newer than BaseOS's 3.4.30" >&2; exit 1; }
done
# The GPU cores are built for GLES; one linking desktop GL would not load on BaseOS.
for c in parallel_n64 nodosumi flycast vecx; do
  ! readelf -d "$out/System/${c}_libretro.so" | grep -q 'libGL\.so\|libOpenGL\|libGLX'
done
# The firmware has no desktop GL, so Beetle VB, which names it, loads on the card's shim.
file "$out/System/lib/libGL.so.1" | grep -q aarch64
# PSP runs in standalone PPSSPP-SDL, beside its launcher and its own SDL.
for f in PPSSPPSDL libs/libunslot-ppsspp.so; do
  file "$out/System/ppsspp/$f" | grep -q aarch64
done
test -f "$out/System/ppsspp/launch.sh"
test -f "$out/System/ppsspp/assets/ppge_atlas.zim"
test -s "$out/System/licenses/ppsspp.manifest"
file "$out/System/libslotcast.so" | grep -q aarch64
test -s "$out/System/licenses/libslotcast.meta"
test -s "$out/System/licenses/cores.manifest"
for b in tailscaled wireguard-go syncthing samba/bin/smbd samba/bin/smbpasswd; do
  file "$out/System/services/$b" | grep -q aarch64
done
test -f "$out/System/services/samba/lib/libnsl.so.1"
for v in streams_xattr.so xattr_tdb.so; do
  file "$out/System/services/samba/lib/vfs/$v" | grep -q aarch64
done
test -s "$out/System/licenses/services.manifest"
# R. Savant's per-system overlays for all three H700 screen sizes, beside the GBA SP frame.
test -s "$out/System/bezels/640x480.png"
test -s "$out/System/licenses/overlays.meta"
for size in 640x480 720x480 720x720; do
  test "$(ls "$out/System/overlays/$size"/*/*.png | wc -l)" -ge 15
done
# A fork may ship other wallpapers or none; what it ships must be credited.
if [ -n "$(ls -A assets/wallpapers 2>/dev/null)" ]; then
  test -n "$(ls -A "$out/System/Wallpapers")"
  test -s "$out/System/licenses/wallpapers.txt"
fi
test -x "$out/System/slot"
test -d "$out/Shaders"
for b in mutool ffmpeg; do
  test -x "$out/System/bin/$b"
  file "$out/System/bin/$b" | grep -q aarch64
done
test -s "$out/System/licenses/media.meta"
test -s "$out/System/licenses/mupdf-AGPL-3.0.txt"
test -s "$out/System/licenses/ffmpeg-GPLv3.txt"
gpsp_src_sha="$(cat vendor/gpsp-src.sha)"
test -f "$out/System/licenses/gpsp-${gpsp_src_sha}.tar.gz"
test -f "$out/System/licenses/gpsp-${gpsp_src_sha}.meta"
for p in cores/gpsp/*.patch; do
  test -f "$out/System/licenses/gpsp-$(basename "$p")"
done
mgba_src_commit="$(grep '^commit=' vendor/mgba_libretro.so.meta | cut -d= -f2)"
test -f "$out/System/licenses/mgba-${mgba_src_commit}.meta"
for p in cores/mgba/*.patch; do
  test -f "$out/System/licenses/mgba-$(basename "$p")"
done
# The DS: DraStic, its SDL and slot's volume hook beside the launcher, with their notes.
for f in drastic libs/libSDL2-2.0.so.0 libs/libunslot-drastic.so; do
  file "$out/System/drastic/$f" | grep -q aarch64
done
test -f "$out/System/drastic/launch.sh"
test -f "$out/System/drastic/drastic.cfg"
test -s "$out/System/drastic/game_database.xml"
for f in drastic.manifest drastic_readme.txt SDL-LICENSE.txt; do
  test -s "$out/System/licenses/$f"
done
# The browser, which a tree goes without if task browser has not been run.
for f in unslot-browser libs/libSDL2-2.0.so.0; do
  file "$out/System/browser/$f" | grep -q aarch64
done
test -f "$out/System/browser/launch.sh"
test -n "$(ls "$out/System/browser/licenses")"
# Shims from before slot's bridge draw past it, and slot ends the game as crashed.
for f in drastic/libs/libunslot-drastic.so ppsspp/libs/libunslot-ppsspp.so \
  pico8/libunslot-pico8.so pico8/libunslot-pico8-64.so; do
  grep -q UNSLOT_BRIDGE "$out/System/$f" || { echo "$f has no bridge" >&2; exit 1; }
done
# PortMaster's ports: unslot's control.txt and harbourmaster beside PortMaster's
# runtime, tools and LÖVE, the H700 SDL they run on and the libraries BaseOS lacks, and
# bash and zip for their scripts, with where each came from.
for f in control.txt device_info.txt funcs.txt PortMasterDialog.txt gamecontrollerdb.txt version \
  harbourmaster utils/patcher.txt runtimes/love_11.5/love.txt; do
  test -s "$out/System/PortMaster/$f"
done
for f in gptokeyb gptokeyb2 libinterpose.aarch64.so portmsg.aarch64 sdl2imgshow.aarch64 \
  7zzs.aarch64 xdelta3 runtimes/love_11.5/love.aarch64 \
  runtimes/love_11.5/libs.aarch64/libtheoradec.so.1 \
  libs.aarch64/libSDL2-2.0.so.0 libs.aarch64/libopenal.so.1 \
  libs.aarch64/libvorbisfile.so.3 libs.aarch64/libvorbisenc.so.2 \
  libs.aarch64/libmpg123.so.0 libs.aarch64/libcairo.so.2 \
  libs.aarch64/libSDL2_mixer-2.0.so.0 libs.aarch64/libcurl.so.4; do
  file "$out/System/PortMaster/$f" | grep -q aarch64
done
for f in gptokeyb.armhf gptokeyb2.armhf libinterpose.armhf.so sdl2imgshow.armhf \
  7zzs.armhf xdelta3.armhf libs.armhf/libbz2.so.1.0 libs.armhf/libopenal.so.1 \
  libs.armhf/libSDL2_mixer-2.0.so.0 libs.armhf/libcairo.so.2; do
  file "$out/System/PortMaster/$f" | grep -q 'ARM, EABI5'
done
file "$out/System/bin/bash" | grep -q 'aarch64.*statically linked'
for f in zip unzip patch zstd xz make patchelf; do
  test -x "$out/System/bin/$f"
  file "$out/System/bin/$f" | grep -q aarch64
done
for f in jq lscpu cabextract mpg123 oggdec rsync file; do
  test -x "$out/System/bin/$f"
  test -x "$out/System/libexec/$f"
  file "$out/System/libexec/$f" | grep -q aarch64
done
test -x "$out/System/bin/python3"
test -x "$out/System/bin/python"
file "$out/System/python3/bin/python3.10" | grep -q aarch64
test -s "$out/System/python3/lib/python310.zip"
test -s "$out/System/share/misc/magic.mgc"
for f in portmaster.manifest portmaster-MIT.txt portmaster-gptokeyb-LICENSE.txt portmaster-gptokeyb2-LICENSE.txt \
  portmaster-love-LICENSE.txt libopenal1-copyright.txt bash-copyright.txt zip-copyright.txt \
  python3.10-minimal-copyright.txt ca-certificates-copyright.txt; do
  test -s "$out/System/licenses/$f"
done
test -s "$out/System/ssl/ca-certificates.crt"
