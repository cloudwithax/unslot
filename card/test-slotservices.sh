#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/slotservices.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

make_fake() {
	path="$1"
	out="$2"
	shift 2
	mkdir -p "$(dirname "$path")"
	{
		echo '#!/bin/sh'
		echo "printf '%s\\n' \"\$*\" >> \"$out\""
		for line in "$@"; do echo "$line"; done
		echo 'exit 0'
	} > "$path"
	chmod 755 "$path"
}

reset() {
	rm -rf "$TMP/run" "$TMP/data" "$TMP/svc" "$TMP/bin" "$TMP/wg" "$TMP"/*.log "$TMP/tun" "$TMP/card"
	mkdir -p "$TMP/run" "$TMP/data" "$TMP/bin" "$TMP/wg"
	printf 'root:$6$old$hash:19000:0:99999:7:::\nnobody:*:19000:0:99999:7:::\n' > "$TMP/run/shadow"
	make_fake "$TMP/bin/dropbear" "$TMP/dropbear.log" "sleep 30 & echo \$! > \"$TMP/run/dropbear.pid\""
	make_fake "$TMP/bin/mkpasswd" "$TMP/mkpasswd.log" 'printf "\$6\$salt\$%s" "$(cat)"'
	make_fake "$TMP/bin/killall" "$TMP/killall.log"
	# BaseOS's dropbear, when FAKE_BASEOS_SSH says it is up.
	make_fake "$TMP/bin/pidof" "$TMP/pidof.log" '[ "${FAKE_BASEOS_SSH:-}" = yes ] && echo 4242 && exit 0' 'exit 1'
	make_fake "$TMP/bin/ip" "$TMP/ip.log"
	make_fake "$TMP/svc/samba/bin/smbpasswd" "$TMP/smbpasswd.log" "cat > \"$TMP/smbpasswd.in\""
	make_fake "$TMP/svc/samba/bin/smbd" "$TMP/smbd.log" "sleep 30 & echo \$! > \"$TMP/run/slotsamba/smbd-smb.conf.pid\""
	mkdir -p "$TMP/svc/samba/lib/vfs"
	: > "$TMP/svc/samba/lib/vfs/streams_xattr.so"
	: > "$TMP/svc/samba/lib/vfs/xattr_tdb.so"
	# tailscaled stays up and opens its socket; as the CLI it says what it was asked.
	make_fake "$TMP/svc/tailscaled" "$TMP/tailscaled.log" \
		"[ \"\${TS_BE_CLI:-}\" = 1 ] && exit 0" \
		": > \"$TMP/run/tailscale/tailscaled.sock\"" \
		'sleep 30'
	# syncthing writes a config with the defaults for new folders, and knows its device ID.
	make_fake "$TMP/svc/syncthing" "$TMP/syncthing.log" \
		"[ \"\$1\" = generate ] && : > \"\${2#--home=}/.syncthing.tmp.1\" && cat > \"$TMP/syncthing.in\" && printf '%s\\n' '<folder id=\"\" label=\"\" path=\"\" type=\"sendreceive\" ignorePerms=\"false\">' '<folder id=\"saves\" path=\"/x\" ignorePerms=\"false\">' > \"\${2#--home=}/config.xml\"" \
		"[ \"\$1\" = device-id ] && echo ABCDEFG-1234567" \
		"[ \"\$1\" = serve ] && exec sleep 30"
	make_fake "$TMP/svc/wireguard-go" "$TMP/wg.log" ": > \"$TMP/wg/wg0.sock\""
}

run() {
	PATH="$TMP/bin:$PATH" \
		AGS_SERVICES="$TMP/svc" AGS_RUN="$TMP/run" AGS_DATA="$TMP/data" \
		AGS_SHADOW="$TMP/run/shadow" AGS_DROPBEAR="$TMP/bin/dropbear" \
		AGS_MKPASSWD="$TMP/bin/mkpasswd" AGS_KILLALL="$TMP/bin/killall" AGS_PIDOF="$TMP/bin/pidof" AGS_IP="$TMP/bin/ip" \
		AGS_TUN="$TMP/tun" AGS_WG_RUN="$TMP/wg" AGS_SERVICES_WAIT_S=2 \
		sh "$SCRIPT" "$@"
}

# SSH.
reset
run ssh on || fail "ssh on failed"
grep -q -- "-r $TMP/data/dropbear/dropbear_ed25519_host_key -B -P $TMP/run/dropbear.pid" \
	"$TMP/dropbear.log" || fail "dropbear was not started with BaseOS's keys"
run ssh on
[ "$(wc -l < "$TMP/dropbear.log")" = 1 ] || fail "a second dropbear was started over the first"
run ssh off
[ -f "$TMP/run/dropbear.pid" ] && fail "ssh off left dropbear running"
run ssh off
grep -q dropbear "$TMP/killall.log" || fail "ssh off with no pidfile did not look for dropbear"
reset
FAKE_BASEOS_SSH=yes run ssh on || fail "ssh on with BaseOS's dropbear up failed"
[ -f "$TMP/dropbear.log" ] && fail "a second dropbear was started beside BaseOS's"

# The password.
reset
echo 'hunter2 two' | run password || fail "password failed"
grep -q '^root:\$6\$salt\$hunter2 two:19000:' "$TMP/run/shadow" || fail "root's hash was not replaced"
grep -q '^nobody:\*:' "$TMP/run/shadow" || fail "another user's line was changed"
grep -q -- '-m sha512 -P 0' "$TMP/mkpasswd.log" || fail "the hash is not sha512 from stdin"
: | run password 2>/dev/null && fail "an empty stdin set a password"

# Samba.
reset
echo 'pw' | run samba on /mnt/card || fail "samba on failed"
grep -q 'path = /mnt/card' "$TMP/run/slotsamba/smb.conf" || fail "the card is not what is shared"
grep -q 'max protocol = SMB2' "$TMP/run/slotsamba/smb.conf" || fail "SMB1 is still offered"
grep -q 'guest ok = no' "$TMP/run/slotsamba/smb.conf" || fail "guests can get in"
grep -q "vfs objects = $TMP/svc/samba/lib/vfs/streams_xattr.so $TMP/svc/samba/lib/vfs/xattr_tdb.so" \
	"$TMP/run/slotsamba/smb.conf" || fail "named streams VFS modules were not wired"
grep -q "xattr_tdb:file = $TMP/run/slotsamba/lock/xattr.tdb" \
	"$TMP/run/slotsamba/smb.conf" || fail "xattr_tdb did not point into /run"
grep -q -- "-s -a root" "$TMP/smbpasswd.log" || fail "root was not given a Samba password"
[ "$(cat "$TMP/smbpasswd.in")" = "$(printf 'pw\npw')" ] || fail "smbpasswd was not told the password twice"
grep -q -- "-s $TMP/run/slotsamba/smb.conf -D" "$TMP/smbd.log" || fail "smbd was not started on slot's config"
echo 'pw' | run samba on /mnt/card || fail "samba on again failed"
[ "$(grep -c -- '-D' "$TMP/smbd.log")" = 1 ] || fail "a running smbd was started again for the same share"
echo 'new' | run samba on /mnt/card || fail "samba on with a new password failed"
[ "$(grep -c -- '-D' "$TMP/smbd.log")" = 2 ] || fail "a new password did not start smbd again"
run samba off
grep -q smbd "$TMP/killall.log" || fail "samba off left the connections' smbds"

# The service is launched in the background; wait for the fake to record its startup.
wait_syncthing() {
    attempts=0
    while [ "$(grep -c '^serve' "$TMP/syncthing.log" || true)" -lt "$1" ]; do
        attempts=$((attempts + 1))
        [ "$attempts" -lt 40 ] || return 1
        sleep 0.05
    done
}

# Syncthing.
reset
mkdir -p "$TMP/card"
echo 'pw' | run syncthing on "$TMP/card" > "$TMP/st.out" || fail "syncthing on failed"
wait_syncthing 1 || fail "syncthing did not start"
[ "$(cat "$TMP/st.out")" = ABCDEFG-1234567 ] || fail "syncthing on did not print the device ID"
grep -q -- "generate --home=$TMP/card/Config/syncthing --gui-user=root --gui-password=-" "$TMP/syncthing.log" ||
	fail "syncthing was not set up on the card with root's login"
[ ! -e "$TMP/card/Config/syncthing/.syncthing.tmp.1" ] || fail "syncthing's unfinished save was left on the card"
[ "$(cat "$TMP/syncthing.in")" = pw ] || fail "the password did not reach syncthing generate"
grep -q "<folder id=\"\" label=\"\" path=\"$TMP/card\" .*ignorePerms=\"true\"" "$TMP/card/Config/syncthing/config.xml" ||
	fail "new folders do not default to the card"
grep -q '<folder id="saves" path="/x" ignorePerms="false">' "$TMP/card/Config/syncthing/config.xml" ||
	fail "a folder already set up was changed"
grep -q -- "serve --home=$TMP/card/Config/syncthing --no-browser --no-restart --no-upgrade --gui-address=0.0.0.0:8384" \
	"$TMP/syncthing.log" || fail "syncthing was not served on the network"
kill -0 "$(cat "$TMP/run/slot-syncthing.pid")" 2>/dev/null || fail "syncthing is not running"
echo 'pw' | run syncthing on "$TMP/card" > "$TMP/st.out" || fail "syncthing on again failed"
[ "$(cat "$TMP/st.out")" = ABCDEFG-1234567 ] || fail "syncthing on again did not print the device ID"
[ "$(grep -c '^serve' "$TMP/syncthing.log")" = 1 ] || fail "a running syncthing was started again for the same card"
echo 'new' | run syncthing on "$TMP/card" > /dev/null || fail "syncthing on with a new password failed"
wait_syncthing 2 || fail "syncthing did not restart"
[ "$(grep -c '^serve' "$TMP/syncthing.log")" = 2 ] || fail "a new password did not start syncthing again"
run syncthing off
[ -f "$TMP/run/slot-syncthing.pid" ] && fail "syncthing off left syncthing running"
: | run syncthing on "$TMP/card" 2>/dev/null && fail "syncthing started with no password"

# Tailscale.
reset
run tailscale on || fail "tailscale on failed"
grep -q -- "--statedir=$TMP/data/tailscale --socket=$TMP/run/tailscale/tailscaled.sock" \
	"$TMP/tailscaled.log" || fail "tailscaled was not started on slot's state and socket"
grep -q -- "--tun=userspace-networking" "$TMP/tailscaled.log" || fail "with no TUN, tailscaled still wanted one"
run tailscale on
[ "$(grep -c statedir "$TMP/tailscaled.log")" = 1 ] || fail "a second tailscaled was started"
run tailscale cli status --json
grep -q -- "--socket=$TMP/run/tailscale/tailscaled.sock status --json" "$TMP/tailscaled.log" ||
	fail "the CLI did not go to slot's tailscaled"
run tailscale off
[ -f "$TMP/run/slot-tailscaled.pid" ] && fail "tailscale off left tailscaled running"

# WireGuard.
reset
run vpn up 2>/dev/null && fail "a tunnel came up with no TUN device"
reset
# A character device stands in for /dev/net/tun.
ln -s /dev/null "$TMP/tun"
run vpn up || fail "vpn up failed"
grep -q '^wg0$' "$TMP/wg.log" || fail "wireguard-go was not started on wg0"
grep -q 'link del wg0' "$TMP/ip.log" || fail "a stale wg0 was not cleared first"
run vpn down
[ -e "$TMP/wg/wg0.sock" ] && fail "vpn down left the socket"
[ "$(grep -c 'link del wg0' "$TMP/ip.log")" = 2 ] || fail "vpn down left wg0"

run nonsense 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "an unknown verb exited $rc, want 2"

pkill -f "$TMP" 2>/dev/null || true
if [ "$FAILS" -gt 0 ]; then
	echo "$FAILS failure(s)"
	exit 1
fi
echo "slotservices: ok"
