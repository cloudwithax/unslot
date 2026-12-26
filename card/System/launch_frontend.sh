#!/bin/sh
SD="${SLOT_ROOT:-/mnt/sdcard}"
SYS="$SD/System"

RUN="${AGS_RUN:-/run}"
LOGS="$SD/Logs"
SESSION_MAX=65536
export SLOT_ROOT="$SD"
# Where slot marks a cart while it loads, so one that takes it down is not seated again.
export SLOT_RUN="$RUN"

mkdir -p "$LOGS" 2>/dev/null
for f in slot.log slot.log.1 slot-session.log slot-session.log.1 slot-card.log ags-shutdown-trace.log input-trace.log; do
	[ -f "$SD/$f" ] && mv -f "$SD/$f" "$LOGS/$f"
done
[ -d "$SD/crash" ] && [ ! -e "$LOGS/crash" ] && mv "$SD/crash" "$LOGS/crash"

[ $(wc -c < "$LOGS/slot-session.log" 2>/dev/null || echo 0) -gt "$SESSION_MAX" ] \
	&& mv -f "$LOGS/slot-session.log" "$LOGS/slot-session.log.1"

log() {
	echo "$(date '+%F %T') $*" >> "$LOGS/slot-session.log" 2>/dev/null
}

SLOT_BIN="${AGS_SLOT:-/lib/ld-linux-aarch64.so.1 $SYS/slot}"

# A shelf OS image at the card's root, whatever it is called, takes the handheld from BaseOS to
# shelf's own OS: slot finds it by its header and checks it, and the migrator inside it does the
# rest (crates/slot/src/os_image.rs). The migrator replaces this shell, so nothing holds the card
# open; if it exits, BaseOS runs this again and slot starts. Looked for once a boot, so one that
# arrives while you play waits for a restart, and before System can be swapped below, as an older
# slot would take --os-image for a plain start.
OS="$RUN/os-image"
if [ "${UNSLOT_CHIP:-h700}" = h700 ] && mkdir "$OS" 2>/dev/null; then
	if found="$($SLOT_BIN --os-image "$SD" "$OS/migrate" 2>> "$LOGS/update.log")" && [ -x "$OS/migrate" ]; then
		{ read -r at; read -r size; IFS= read -r image; } <<-EOF
			$found
		EOF
		sync
		cd /
		exec "$OS/migrate" "$image" "$at" "$size" "$SD" > "$OS/log" 2>&1
	fi
elif [ -f "$OS/log" ]; then
	{ echo "$(date '+%F %T') the move to shelf's OS did not finish:"; cat "$OS/log"; } >> "$LOGS/update.log"
	rm -f "$OS/log"
fi

# An update at the card's root, unslot-<version>.pak, from the Updates page or copied there, goes
# in only if unslot's release signed it, or it is the one the Updates page fetched from a custom
# update server: slot checks that and the MinUI.zip inside it against the version and checksum the
# pack gives, and writes the zip out untouched. That is then unpacked and installed as BaseOS
# installs a MinUI.zip. A pack that does not check out is left as .bad, and System is not touched.
#
# UNSLOT_CHIP, which only System/a133p/launch.sh sets, says which chip's packs these are: an
# A133P's are unslot-<version>-a133p.pak and install through .tmp_update/a133p.sh. Only the
# pack's own files leave .tmp_update, as a TrimUI card boots from the updater beside them.
CHIP="${UNSLOT_CHIP:-h700}"
[ "$CHIP" = a133p ] && [ ! -f "$SYS/trace-radio.on" ] && unset AGS_RADIO_TRACE AGS_WPA_LOG
PAKS="unslot-*.pak"
[ "$CHIP" = h700 ] || PAKS="unslot-*-$CHIP.pak"
# TrimUI's BusyBox sort has no -V; it fails before it reads, so a plain sort still gets the list.
pak="$(ls -1 "$SD"/$PAKS 2>/dev/null | { sort -V 2>/dev/null || sort; } | tail -n 1)"
if [ -n "$pak" ]; then
	mkdir -p "$SD/.unslot-update"
	zip="$SD/.unslot-update/pak.zip"
	if version="$($SLOT_BIN --unpack-pak "$pak" "$zip" 2>> "$LOGS/update.log")"; then
		rm -rf "$SD/.tmp_update/unslot" "$SD/.tmp_update/$CHIP.sh"
		# TrimUI's firmware has no unzip, so slot unpacks the pack itself there.
		if command -v unzip > /dev/null 2>&1; then
			unpack() { unzip -o -q "$zip" '.tmp_update/*' -d "$SD"; }
		else
			unpack() { $SLOT_BIN --unzip "$zip" "$SD" .tmp_update/; }
		fi
		if unpack 2>> "$LOGS/update.log" && sh "$SD/.tmp_update/$CHIP.sh" > /dev/null 2>&1; then
			rm -f "$SD"/$PAKS
			# slot leaves this for a custom update server's pack, naming the server.
			[ ! -f "$SD/.unslot-update/from-server" ] ||
				mv -f "$SD/.unslot-update/from-server" "$SYS/from-server"
		else
			echo "$(date '+%F %T') $version did not install; left as $(basename "$pak").bad" >> "$LOGS/update.log"
			mv -f "$pak" "$pak.bad"
			rm -rf "$SD/.tmp_update/unslot" "$SD/.tmp_update/$CHIP.sh"
			rmdir "$SD/.tmp_update" 2>/dev/null
		fi
	else
		echo "$(date '+%F %T') $(basename "$pak") is not an update unslot signed; left as .bad" >> "$LOGS/update.log"
		mv -f "$pak" "$pak.bad"
	fi
	rm -f "$zip" "$SD/.unslot-update/from-server" "$SD/.unslot-update/custom-pak"
	sync
fi

# After an update pack's installer swaps System, the new one has three starts to draw a frame,
# which slot marks by clearing the trial; on the fourth the replaced one goes back, as BaseOS
# does with its own updates.
UPD="$SD/.unslot-update"
if [ -f "$UPD/trial" ] && [ -d "$UPD/System.old" ]; then
	n="$(cat "$UPD/trial" 2>/dev/null)"
	case "$n" in '' | *[!0-9]*) n=0 ;; esac
	n=$((n + 1))
	if [ "$n" -gt "${AGS_UPDATE_TRIES:-3}" ]; then
		echo "$(date '+%F %T') the update never started; putting the old System back" >> "$LOGS/update.log"
		rm -rf "$UPD/System.failed"
		if mv "$SYS" "$UPD/System.failed" && mv "$UPD/System.old" "$SYS"; then
			# The runtimes ports downloaded since are the user's, not the update's.
			for f in "$UPD/System.failed/PortMaster/libs"/*.squashfs; do
				[ -e "$f" ] && [ ! -e "$SYS/PortMaster/libs/${f##*/}" ] || continue
				mkdir -p "$SYS/PortMaster/libs" && mv "$f" "$SYS/PortMaster/libs/"
			done
			rm -rf "$UPD/System.failed"
		fi
		rm -f "$UPD/trial"
	else
		echo "$n" > "$UPD/trial"
	fi
	sync
fi

# The power LED, through BaseOS's AXP2202 driver; TrimUI's firmware does not let it be set.
pid="$(cat "$RUN/slot-led.pid" 2>/dev/null)"
if [ "$CHIP" = h700 ] && { [ -z "$pid" ] || [ ! -d "/proc/$pid" ]; }; then
	sh "$SYS/led.sh" once
	sh "$SYS/led.sh" loop > /dev/null 2>&1 &
	echo $! > "$RUN/slot-led.pid"
fi

echo "|/bin/sh $SYS/coresave.sh %p %s %e %t" > /proc/sys/kernel/core_pattern 2>/dev/null

# BaseOS runs the CPU flat out but leaves the Mali on its lowest clock, 420 MHz, which its
# governor never raises; the driver's performance scene holds it at 648 MHz.
# The A133P has no such scene, and the shell would say so each time.
scene=/sys/class/devfreq/gpu/device/scenectrl/command
[ -w "$scene" ] && echo 1 > "$scene" 2> /dev/null

# A port slot quit for, from the Apps page: it runs from its own folder with slot gone, and slot
# starts once it ends. The note goes first, so a port that hangs the device is not run again.
#
# A port's script from PortMaster looks for PortMaster at /opt/tools/PortMaster and for its own
# files under /roms/ports, and is written for bash, whose >(tee log.txt) needs /dev/fd; BaseOS
# has none of them, so the runtime in System/PortMaster, the card's Ports, bash and /proc's fd
# links are put there, and System/bin, with bash, goes on the PATH. A real folder or file
# already at one of those places is left alone. SLOT_FS moves the root filesystem, for the tests.
#
# Before such a port runs, slot offers the PortMaster runtimes its port.json names and the card
# has not got for download, on screen, and the port is not run without them. While it runs, slot
# reads the volume keys and sets the codec's volume by them, as ports play through ALSA alone.
FS="${SLOT_FS:-}"

# A firmware with no root certificates of its own (TrimUI's stock OS has no /etc/ssl) uses the
# Mozilla CA bundle on the card, so curl, Syncthing, Tailscale and ports can verify HTTPS.
if [ ! -f "$FS/etc/ssl/certs/ca-certificates.crt" ] && [ -f "$SYS/ssl/ca-certificates.crt" ]; then
	export SSL_CERT_FILE="$SYS/ssl/ca-certificates.crt"
	export CURL_CA_BUNDLE="$SSL_CERT_FILE"
fi

# writable_dir DIR: true only if a file can actually be created in DIR. BusyBox's `[ -w ]`
# checks mode bits alone and lies on a read-only ext4 root filesystem (BaseOS 1.6+).
writable_dir() {
	[ -d "$1" ] || return 1
	probe="$1/.unslot-wtest.$$"
	( : > "$probe" ) 2>/dev/null && rm -f "$probe" 2>/dev/null
}

# Root's SSH keys. A BaseOS update brings a fresh root filesystem, and an empty /root with it, but
# keeps /data, where dropbear's host keys are; so the keys live beside those, and
# /root/.ssh/authorized_keys, where dropbear looks, points there. Keys in a real file there join
# the kept ones first.
KEYS="$FS/root/.ssh/authorized_keys"
KEPT="$FS/data/dropbear/authorized_keys"
if [ -d "$FS/data/dropbear" ] && [ ! -L "$KEYS" ] &&
	{ writable_dir "$FS/root" || writable_dir "$FS/root/.ssh" || { [ ! -e "$FS/root" ] && writable_dir "${FS:-/}"; }; }; then
	if [ -f "$KEYS" ]; then
		cat "$KEPT" "$KEYS" 2> /dev/null | awk 'NF && !seen[$0]++' > "$KEPT.new" &&
			mv -f "$KEPT.new" "$KEPT"
	fi
	touch "$KEPT" && chmod 600 "$KEPT" && mkdir -p "$FS/root/.ssh" && chmod 700 "$FS/root/.ssh" &&
		ln -sfn "$KEPT" "$KEYS"
fi

# link TARGET AT: AT made a link to TARGET, unless something other than a link is there.
link() {
	[ -e "$2" ] && [ ! -L "$2" ] && return 0
	mkdir -p "$(dirname "$2")" 2>/dev/null && ln -sfn "$1" "$2" 2>/dev/null
}

if [ -f "$SD/.unslot-port" ]; then
	port="$(cat "$SD/.unslot-port")"
	rm -f "$SD/.unslot-port"
	sync
	if [ -f "$port" ]; then
		case "$port" in
		"$SD/Ports/"*)
			link "$SYS/PortMaster" "$FS/opt/tools/PortMaster" || true
			link "$SD/Ports" "$FS/roms/ports" || true
			# When / is read-only (BaseOS 1.6+), /opt/tools/PortMaster and /roms/ports cannot
			# be created; PortMaster scripts also check $XDG_DATA_HOME/PortMaster, and
			# control.txt uses $UNSLOT_PORT_DIR so /$directory/ports resolves through tmpfs.
			export XDG_DATA_HOME="$SYS"
			if [ -d "$FS/roms/ports" ]; then
				export UNSLOT_PORT_DIR="roms"
			else
				mkdir -p /tmp/unslot-roms && ln -sfn "$SD/Ports" /tmp/unslot-roms/ports
				export UNSLOT_PORT_DIR="tmp/unslot-roms"
			fi
			# Ensure PortMaster helpers stay executable on ext4 cards even if copied or
			# unpacked without Unix modes.
			for bin in "$SYS/bin"/* "$SYS/libexec"/* "$SYS/python3/bin"/* \
				"$SYS/PortMaster/gptokeyb" "$SYS/PortMaster/gptokeyb2" \
				"$SYS/PortMaster/gptokeyb.armhf" "$SYS/PortMaster/gptokeyb2.armhf" \
				"$SYS/PortMaster/portmsg.aarch64" "$SYS/PortMaster/sdl2imgshow.aarch64" \
				"$SYS/PortMaster/sdl2imgshow.armhf" "$SYS/PortMaster/harbourmaster" \
				"$SYS/PortMaster/7zzs.aarch64" "$SYS/PortMaster/7zzs.armhf" \
				"$SYS/PortMaster/innoextract.aarch64" "$SYS/PortMaster/xdelta3" \
				"$SYS/PortMaster/xdelta3.armhf" "$SYS/PortMaster/astcenc.aarch64" \
				"$SYS/PortMaster/sdl_resolution.aarch64" \
				"$SYS/PortMaster/runtimes/love_11.5/love.aarch64"; do
				[ -f "$bin" ] && [ ! -x "$bin" ] && chmod 755 "$bin" 2>/dev/null || true
			done
			# BaseOS init leaves HOME=/ (or /root on a read-only rootfs), which breaks ports
			# that create $HOME/mono or bind-mount $HOME/.config/*.
			if [ -z "${HOME:-}" ] || [ "$HOME" = "/" ] || ! writable_dir "$HOME"; then
				if writable_dir "$FS/root"; then
					export HOME="$FS/root"
				else
					mkdir -p /tmp/unslot-home && export HOME=/tmp/unslot-home
				fi
			fi
			[ -e "$FS/bin/bash" ] || link "$SYS/bin/bash" "$FS/bin/bash" || true
			[ -e "$FS/usr/bin/python3" ] || [ ! -f "$SYS/bin/python3" ] || link "$SYS/bin/python3" "$FS/usr/bin/python3" || true
			[ -e "$FS/usr/bin/python" ] || [ ! -f "$SYS/bin/python" ] || link "$SYS/bin/python" "$FS/usr/bin/python" || true
			[ -e "$FS/dev/fd" ] || link /proc/self/fd "$FS/dev/fd" || true
			for i in 0:stdin 1:stdout 2:stderr; do
				[ -e "$FS/dev/${i#*:}" ] || link "/proc/self/fd/${i%%:*}" "$FS/dev/${i#*:}" || true
			done
			export PATH="$SYS/bin:$PATH"
			portmaster=1
			;;
		esac
		run=sh
		head -n 1 "$port" | grep -q bash && command -v bash > /dev/null && run=bash
		log "port $port"
		if [ -n "${portmaster:-}" ] && ! $SLOT_BIN --port-runtimes "$port" >> "$LOGS/ports.log" 2>&1; then
			log "port not run: a runtime it needs is not on the card"
		else
			(
				cd "$(dirname "$port")" || exit
				# The foreground supervisor owns the port and restores the mixer before returning.
				if [ -n "${portmaster:-}" ]; then
					$SLOT_BIN --port-volume "$run" "$port"
				else
					$run "$port"
				fi
			) >> "$LOGS/ports.log" 2>&1
			log "port ended $?"
		fi
	fi
fi

# Profiling. With System/trace-ftrace.on, slot records its frame trace (SLOT_FTRACE, which its core
# host joins), Nodosumi its own (NODOSUMI_FTRACE) and slot logs its pacing and input latency, all
# for tools/ftrace_dump.py and Nodosumi's tools/ftrace/analyze.py. They go to Logs/ftrace; a start
# after one where a core recorded keeps that one, with its slot.log, in Logs/ftrace.1. With
# System/trace-ftrace-fine.on as well, Nodosumi also times the zones it enters thousands of times
# a frame and counts each frame's SH4 and ARM7 instructions and the SH4's loads and stores that
# miss fastmem, which costs more.
if [ -f "$SYS/trace-ftrace.on" ]; then
	TRACE="$LOGS/ftrace"
	if [ -f "$TRACE/nodo-trace.bin" ]; then
		rm -rf "$TRACE.1"
		mv "$TRACE" "$TRACE.1"
		[ -f "$LOGS/slot.log" ] && cp "$LOGS/slot.log" "$TRACE.1/slot.log"
	fi
	mkdir -p "$TRACE"
	export SLOT_FTRACE="$TRACE/slot-trace.bin" NODOSUMI_FTRACE="$TRACE/nodo-trace.bin" SLOT_TRACE_LATENCY=1
	[ -f "$SYS/trace-ftrace-fine.on" ] && export NODOSUMI_FTRACE_FINE=1 NODOSUMI_COUNT_INSTRS=1
	log "tracing to $TRACE${NODOSUMI_FTRACE_FINE:+, fine}"
fi

[ -f "$LOGS/slot.log" ] && mv -f "$LOGS/slot.log" "$LOGS/slot.log.1"
log "exec $SYS/slot"

# The firmware has OpenGL ES 2 and no desktop OpenGL, and cores built for a desktop name libGL in
# their headers whether or not they draw with it; the loader refuses such a core without the
# System/lib/libGL.so.1 shim, which hands GLES 2's own entry points on. Only slot gets it: a port's
# SDL or gl4es that found a libGL would pick desktop GL over the GLES it has.
LD_LIBRARY_PATH="$SYS/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" exec $SLOT_BIN > "$LOGS/slot.log" 2>&1
