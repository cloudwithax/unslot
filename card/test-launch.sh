#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/launch_frontend.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM

setup() {
	rm -rf "$TMP/card" "$TMP/run" "$TMP/fs" "$TMP/asked"
	mkdir -p "$TMP/card/System" "$TMP/run" "$TMP/fs"
	: > "$TMP/card/System/led.sh"
}

# slot stands in as a script that notes what it was asked, and refuses a port's runtimes when
# REFUSE is there.
launch() {
	SLOT_ROOT="$TMP/card" AGS_RUN="$TMP/run" SLOT_FS="$TMP/fs" AGS_SLOT="sh $TMP/slot" \
		sh "$SCRIPT" 2>/dev/null || true
}
cat > "$TMP/slot" <<EOF
#!/bin/sh
echo "\$*" >> "$TMP/asked"
[ "\$1" = --port-runtimes ] && [ -e "$TMP/REFUSE" ] && exit 1
[ "\$1" = --port-volume ] && { shift; exec "\$@"; }
exit 0
EOF

fail() {
	echo "launch: $*" >&2
	exit 1
}

setup
echo "old run" > "$TMP/card/slot.log"
echo "older run" > "$TMP/card/slot.log.1"
echo "12:00:00 exec" > "$TMP/card/slot-session.log"
echo "alarm" > "$TMP/card/slot-card.log"
echo "boot" > "$TMP/card/ags-shutdown-trace.log"
echo "keys" > "$TMP/card/input-trace.log"
mkdir -p "$TMP/card/crash"
echo "pid=1" > "$TMP/card/crash/cores.log"
launch
for f in slot.log slot.log.1 slot-session.log slot-card.log ags-shutdown-trace.log input-trace.log crash; do
	[ ! -e "$TMP/card/$f" ] || fail "$f was left at the root of the card"
done
[ "$(cat "$TMP/card/Logs/slot.log.1")" = "old run" ] || fail "the last run's log was not kept"
[ "$(cat "$TMP/card/Logs/slot-card.log")" = "alarm" ] || fail "slot-card.log did not move"
[ "$(cat "$TMP/card/Logs/ags-shutdown-trace.log")" = "boot" ] || fail "the shutdown trace did not move"
[ "$(cat "$TMP/card/Logs/input-trace.log")" = "keys" ] || fail "the input trace did not move"
[ "$(cat "$TMP/card/Logs/crash/cores.log")" = "pid=1" ] || fail "crash/ did not move"
[ "$(head -1 "$TMP/card/Logs/slot-session.log")" = "12:00:00 exec" ] || fail "the session log lost its history"
tail -1 "$TMP/card/Logs/slot-session.log" | grep -Eq '^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9:]{8} exec ' \
	|| fail "the session line has no date: $(tail -1 "$TMP/card/Logs/slot-session.log")"

setup
mkdir -p "$TMP/card/Logs"
echo "this run" > "$TMP/card/Logs/slot.log"
launch
[ "$(cat "$TMP/card/Logs/slot.log.1")" = "this run" ] || fail "slot.log did not rotate"

setup
mkdir -p "$TMP/card/Logs"
head -c 70000 /dev/zero | tr '\0' 'x' > "$TMP/card/Logs/slot-session.log"
launch
[ "$(wc -c < "$TMP/card/Logs/slot-session.log.1")" -eq 70000 ] || fail "a full session log did not rotate"
[ "$(grep -c . "$TMP/card/Logs/slot-session.log")" = "1" ] || fail "the new session log did not start fresh"

setup
mkdir -p "$TMP/card/Logs"
head -c 1000 /dev/zero | tr '\0' 'x' > "$TMP/card/Logs/slot-session.log"
launch
[ ! -e "$TMP/card/Logs/slot-session.log.1" ] || fail "a small session log rotated"

# An update on trial counts its starts, and the System it replaced goes back after three.
setup
mkdir -p "$TMP/card/.unslot-update/System.old"
echo old > "$TMP/card/.unslot-update/System.old/slot"
echo new > "$TMP/card/System/slot"
echo 0 > "$TMP/card/.unslot-update/trial"
launch
[ "$(cat "$TMP/card/.unslot-update/trial")" = 1 ] || fail "a start on trial was not counted"
launch
launch
[ "$(cat "$TMP/card/System/slot")" = new ] || fail "the update was put back before its third start"
launch
[ "$(cat "$TMP/card/System/slot")" = old ] || fail "an update that never started was kept"
[ ! -e "$TMP/card/.unslot-update/trial" ] || fail "the trial outlived the rollback"
[ ! -e "$TMP/card/.unslot-update/System.failed" ] || fail "the failed System was left on the card"
grep -q "putting the old System back" "$TMP/card/Logs/update.log" || fail "the rollback was not logged"

# Runtimes ports downloaded while the update was on trial go back with the old System.
setup
mkdir -p "$TMP/card/.unslot-update/System.old" "$TMP/card/System/PortMaster/libs"
echo old > "$TMP/card/.unslot-update/System.old/slot"
echo godot > "$TMP/card/System/PortMaster/libs/frt_3.5.2.squashfs"
echo 3 > "$TMP/card/.unslot-update/trial"
launch
[ "$(cat "$TMP/card/System/slot")" = old ] || fail "an update that never started was kept"
[ "$(cat "$TMP/card/System/PortMaster/libs/frt_3.5.2.squashfs" 2>/dev/null)" = godot ] ||
	fail "a runtime downloaded on trial was lost in the rollback"

# A confirmed update, with no trial left, is started as it is.
setup
mkdir -p "$TMP/card/.unslot-update"
echo new > "$TMP/card/System/slot"
launch
launch
launch
launch
[ "$(cat "$TMP/card/System/slot")" = new ] || fail "a System with no trial was rolled back"

# A port slot quit for runs once, from its own folder, before slot starts again.
setup
mkdir -p "$TMP/card/Ports/game"
printf '#!/bin/bash\npwd > "$1ran"; echo said\n' > "$TMP/card/Ports/Game.sh"
printf '%s' "$TMP/card/Ports/Game.sh" > "$TMP/card/.unslot-port"
launch
[ "$(cat "$TMP/card/Ports/ran")" = "$TMP/card/Ports" ] || fail "the port did not run from its folder"
[ ! -e "$TMP/card/.unslot-port" ] || fail "the port was left to run again"
grep -q said "$TMP/card/Logs/ports.log" || fail "the port's output was not logged"
rm "$TMP/card/Ports/ran"
launch
[ ! -e "$TMP/card/Ports/ran" ] || fail "the port ran a second time"

# A PortMaster port finds PortMaster, its own files under /roms/ports and bash where it looks,
# and what is in System/bin on its PATH.
setup
mkdir -p "$TMP/card/Ports/game" "$TMP/card/System/PortMaster" "$TMP/card/System/bin"
printf '#!/bin/sh\necho tool\n' > "$TMP/card/System/bin/unslot-tool"
printf '#!/bin/sh\necho py\n' > "$TMP/card/System/bin/python3"
printf '#!/bin/sh\necho py\n' > "$TMP/card/System/bin/python"
chmod +x "$TMP/card/System/bin/unslot-tool" "$TMP/card/System/bin/python3" "$TMP/card/System/bin/python"
printf '#!/bin/bash\nunslot-tool > game/ran\n' > "$TMP/card/Ports/Game.sh"
printf '%s' "$TMP/card/Ports/Game.sh" > "$TMP/card/.unslot-port"
launch
[ "$(readlink "$TMP/fs/opt/tools/PortMaster")" = "$TMP/card/System/PortMaster" ] || fail "PortMaster was not linked where ports look"
[ "$(readlink "$TMP/fs/roms/ports")" = "$TMP/card/Ports" ] || fail "Ports was not linked at /roms/ports"
[ "$(readlink "$TMP/fs/bin/bash")" = "$TMP/card/System/bin/bash" ] || fail "bash was not linked"
[ "$(readlink "$TMP/fs/usr/bin/python3")" = "$TMP/card/System/bin/python3" ] || fail "python3 was not linked"
[ "$(readlink "$TMP/fs/usr/bin/python")" = "$TMP/card/System/bin/python" ] || fail "python was not linked"
[ "$(readlink "$TMP/fs/dev/fd")" = /proc/self/fd ] || fail "/dev/fd was not linked for bash's >(...)"
[ "$(readlink "$TMP/fs/dev/stderr")" = /proc/self/fd/2 ] || fail "/dev/stderr was not linked"
[ "$(cat "$TMP/card/Ports/game/ran")" = tool ] || fail "System/bin was not on the port's PATH"
grep -qx -- "--port-runtimes $TMP/card/Ports/Game.sh" "$TMP/asked" || fail "the port's runtimes were not looked for"

# A port whose runtimes are not on the card, and were not downloaded, is not run.
setup
mkdir -p "$TMP/card/Ports"
printf '#!/bin/bash\necho ran > ran\n' > "$TMP/card/Ports/Game.sh"
printf '%s' "$TMP/card/Ports/Game.sh" > "$TMP/card/.unslot-port"
: > "$TMP/REFUSE"
launch
rm "$TMP/REFUSE"
[ ! -e "$TMP/card/Ports/ran" ] || fail "a port without its runtimes ran"
grep -q "port not run" "$TMP/card/Logs/slot-session.log" || fail "the port not run was not logged"

# What is really at those places is left alone.
setup
mkdir -p "$TMP/card/Ports" "$TMP/fs/roms/ports" "$TMP/fs/bin"
echo mine > "$TMP/fs/bin/bash"
printf '#!/bin/sh\n' > "$TMP/card/Ports/Game.sh"
printf '%s' "$TMP/card/Ports/Game.sh" > "$TMP/card/.unslot-port"
launch
[ -d "$TMP/fs/roms/ports" ] && [ ! -L "$TMP/fs/roms/ports" ] || fail "a real /roms/ports was replaced"
[ "$(cat "$TMP/fs/bin/bash")" = mine ] || fail "a bash already there was replaced"

# A firmware without /etc/ssl/certs/ca-certificates.crt gets the card's CA bundle; one with its own keeps it.
setup
mkdir -p "$TMP/card/System/ssl" "$TMP/card/Ports"
echo bundle > "$TMP/card/System/ssl/ca-certificates.crt"
printf '#!/bin/sh\necho "${SSL_CERT_FILE:-}:${CURL_CA_BUNDLE:-}" > certs\n' > "$TMP/card/Ports/Certs.sh"
printf '%s' "$TMP/card/Ports/Certs.sh" > "$TMP/card/.unslot-port"
(unset SSL_CERT_FILE CURL_CA_BUNDLE; launch)
[ "$(cat "$TMP/card/Ports/certs")" = "$TMP/card/System/ssl/ca-certificates.crt:$TMP/card/System/ssl/ca-certificates.crt" ] ||
	fail "the card's CA bundle was not exported when the firmware had none: $(cat "$TMP/card/Ports/certs")"

mkdir -p "$TMP/fs/etc/ssl/certs"
echo system > "$TMP/fs/etc/ssl/certs/ca-certificates.crt"
printf '%s' "$TMP/card/Ports/Certs.sh" > "$TMP/card/.unslot-port"
(unset SSL_CERT_FILE CURL_CA_BUNDLE; launch)
[ "$(cat "$TMP/card/Ports/certs")" = ":" ] ||
	fail "the card's CA bundle overrode the firmware's own: $(cat "$TMP/card/Ports/certs")"

# Root's SSH keys outlive a BaseOS update's fresh /root, kept on /data beside the host keys.
setup
mkdir -p "$TMP/fs/data/dropbear"
echo "ssh-ed25519 AAAA kept" > "$TMP/fs/data/dropbear/authorized_keys"
launch
keys="$TMP/fs/root/.ssh/authorized_keys"
[ -L "$keys" ] || fail "an updated /root was not pointed at the kept keys"
[ "$(cat "$keys")" = "ssh-ed25519 AAAA kept" ] || fail "the kept keys did not come back"
echo "ssh-ed25519 BBBB added" >> "$keys"
grep -q BBBB "$TMP/fs/data/dropbear/authorized_keys" || fail "a key added later was not kept"

setup
mkdir -p "$TMP/fs/data/dropbear" "$TMP/fs/root/.ssh"
echo "ssh-ed25519 AAAA kept" > "$TMP/fs/data/dropbear/authorized_keys"
printf 'ssh-ed25519 AAAA kept\nssh-ed25519 CCCC root\n' > "$TMP/fs/root/.ssh/authorized_keys"
launch
[ -L "$TMP/fs/root/.ssh/authorized_keys" ] || fail "root's own keys file was not made a link"
[ "$(cat "$TMP/fs/data/dropbear/authorized_keys")" = "$(printf 'ssh-ed25519 AAAA kept\nssh-ed25519 CCCC root')" ] ||
	fail "root's own keys did not join the kept ones once each: $(cat "$TMP/fs/data/dropbear/authorized_keys")"

# A firmware with no BaseOS /data, as TrimUI's, is left alone.
setup
launch
[ ! -e "$TMP/fs/root" ] || fail "a firmware without /data/dropbear was given /root/.ssh"

# On a read-only rootfs (BaseOS 1.6+), PortMaster ports still get XDG_DATA_HOME, a writable HOME,
# and UNSLOT_PORT_DIR pointing through /tmp/unslot-roms/ports to the card's Ports.
setup
mkdir -p "$TMP/card/Ports/game" "$TMP/card/System/PortMaster" "$TMP/fs/root"
chmod 555 "$TMP/fs/root" "$TMP/fs"
printf '#!/bin/sh\nprintf "%%s\\n%%s\\n%%s\\n" "$XDG_DATA_HOME" "$UNSLOT_PORT_DIR" "$HOME" > game/env\n' > "$TMP/card/Ports/RO.sh"
printf '%s' "$TMP/card/Ports/RO.sh" > "$TMP/card/.unslot-port"
(HOME="$TMP/fs/root" launch)
chmod 755 "$TMP/fs" "$TMP/fs/root"
[ "$(sed -n '1p' "$TMP/card/Ports/game/env")" = "$TMP/card/System" ] ||
	fail "XDG_DATA_HOME was not set to System on a read-only rootfs"
[ "$(sed -n '2p' "$TMP/card/Ports/game/env")" = "tmp/unslot-roms" ] ||
	fail "UNSLOT_PORT_DIR did not fall back to tmp/unslot-roms on a read-only rootfs"
[ "$(sed -n '3p' "$TMP/card/Ports/game/env")" = "/tmp/unslot-home" ] ||
	fail "HOME did not fall back to /tmp/unslot-home on a read-only /root"

# Cores that name desktop GL are refused by the loader on a firmware without it, so slot gets the
# card's shim on its loader path, first, with what was there after it; a port does not.
setup
mkdir -p "$TMP/card/System/lib" "$TMP/card/Ports"
: > "$TMP/card/System/lib/libGL.so.1"
printf '#!/bin/sh\necho "${LD_LIBRARY_PATH:-}" > %s/loader\n' "$TMP" > "$TMP/slot"
printf '#!/bin/sh\necho "${LD_LIBRARY_PATH:-}" > loader\n' > "$TMP/card/Ports/Loader.sh"
printf '%s' "$TMP/card/Ports/Loader.sh" > "$TMP/card/.unslot-port"
(unset LD_LIBRARY_PATH; launch)
[ "$(cat "$TMP/loader" 2>/dev/null)" = "$TMP/card/System/lib" ] ||
	fail "slot was not given the card's libGL shim: $(cat "$TMP/loader" 2>/dev/null)"
[ -z "$(cat "$TMP/card/Ports/loader" 2>/dev/null)" ] || fail "a port was given the libGL shim"

echo "launch: all passed"

# A shelf OS image slot has checked: its migrator takes the launcher's place, away from the card
# and before an update pack is looked at, and is given the image, the payload and the card. If it
# gives up, the next start is a plain one, and what it said is kept.
setup
cat > "$TMP/migrate" <<EOF
#!/bin/sh
printf '%s\n' "\$@" "\$PWD" > "$TMP/migrated"
echo battery low
exit 1
EOF
cat > "$TMP/os-slot" <<EOF
#!/bin/sh
echo "ran \$1" >> "$TMP/asked"
[ "\$1" = --os-image ] || exit 0
[ -e "$TMP/NONE" ] && exit 1
cp "$TMP/migrate" "\$3" && chmod 755 "\$3"
printf '4096\n123\n%s\n' "$TMP/card/my  image.zip"
EOF
os_launch() {
	SLOT_ROOT="$TMP/card" AGS_RUN="$TMP/run" SLOT_FS="$TMP/fs" AGS_SLOT="sh $TMP/os-slot" \
		sh "$SCRIPT" 2>/dev/null || true
}
echo pack > "$TMP/card/unslot-v9.9.9.pak"
os_launch
[ "$(cat "$TMP/migrated")" = "$(printf '%s\n' "$TMP/card/my  image.zip" 4096 123 "$TMP/card" /)" ] ||
	fail "the migrator was given: $(cat "$TMP/migrated")"
[ "$(cat "$TMP/asked")" = "ran --os-image" ] || fail "slot ran beside the migrator: $(cat "$TMP/asked")"
rm -f "$TMP/migrated" "$TMP/card/unslot-v9.9.9.pak"
os_launch
[ ! -e "$TMP/migrated" ] || fail "the migrator ran twice in one boot"
[ "$(tail -n 1 "$TMP/asked")" = "ran " ] || fail "slot did not start after the migrator gave up"
grep -q "battery low" "$TMP/card/Logs/update.log" || fail "what the migrator said was lost"

setup
: > "$TMP/NONE"
os_launch
[ "$(tail -n 1 "$TMP/asked")" = "ran " ] || fail "slot did not start on a card with no image"
setup
rm -f "$TMP/NONE"
UNSLOT_CHIP=a133p os_launch
! grep -q -- --os-image "$TMP/asked" || fail "an A133P looked for the H700's OS"
