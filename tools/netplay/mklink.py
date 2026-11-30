#!/usr/bin/env python3
"""mklink.py OUT host|join [STEP...] -> an on-device /bin/sh script that runs one netplay session.

Copy the script to the handheld and run it there with slot in a game; run the host's and the
joiner's at about the same time. It opens the link screen, makes sure the wanted role is picked,
presses A, and then watches Logs/slot.log for up to $TIMEOUT seconds (default 10):
  - `slot: netplay: agreed`   -> linked: runs the STEPs, then (host) ends the link
  - `slot: netplay: refused`  -> refused: the screen unplugs by itself
  - the other role's `using`  -> wrong role: cancels with B
  - nothing                   -> no link: cancels with B
and in every case waits for wlan0 to get a home address back, bringing the saved networks up
itself (slotlink.sh link down, slotwifi.sh up Config/wifi.conf) if slot has not within 20 s, and
saving what the Wi-Fi was doing to .sfverify/nohome-* if that does not work either.
Results go to /mnt/sdcard/.sfverify/result.txt; `END <outcome>` is its last line.

A STEP is NAME[+NAME...][:hold_seconds] or sleep:SECONDS, NAME one of A B X Y L1 R1 SELECT START
MENU UP DOWN LEFT RIGHT: the buttons are pressed by writing input events into /dev/input/event1.
"""
import struct
import sys

KEYS = {"A": 0x130, "B": 0x131, "Y": 0x132, "X": 0x133, "L1": 0x134, "R1": 0x135,
        "SELECT": 0x136, "START": 0x137, "MENU": 0x138}
HAT = {"LEFT": (0x10, -1), "RIGHT": (0x10, 1), "UP": (0x11, -1), "DOWN": (0x11, 1)}


def ev(kind, code, value):
    return struct.pack("<qqHHi", 0, 0, kind, code, value) + struct.pack("<qqHHi", 0, 0, 0, 0, 0)


def chord(name):
    downs, ups = [], []
    for part in name.split("+"):
        if part in KEYS:
            downs.append(ev(1, KEYS[part], 1)); ups.insert(0, ev(1, KEYS[part], 0))
        elif part in HAT:
            code, v = HAT[part]
            downs.append(ev(3, code, v)); ups.insert(0, ev(3, code, 0))
        else:
            sys.exit(f"unknown key {part}")
    return downs, ups


out, role, play = sys.argv[1], sys.argv[2], sys.argv[3:]
want = {"host": "Host", "join": "Join"}[role]
octal = lambda b: "".join(f"\\{c:03o}" for c in b)


def press(step):
    name, _, arg = step.partition(":")
    name = name.upper()
    if name == "SLEEP":
        return [f"sleep {float(arg)}"]
    hold = float(arg) if arg else 0.12
    downs, ups = chord(name)
    lines = []
    for i, b in enumerate(downs):
        lines.append(f"printf '{octal(b)}' > /dev/input/event1")
        if i + 1 < len(downs):
            lines.append("sleep 0.08")
    lines.append(f"sleep {hold}")
    lines += [f"printf '{octal(b)}' > /dev/input/event1" for b in ups]
    lines.append("sleep 0.25")
    return lines


def fn(name, steps):
    return [f"{name}() {{"] + ["  " + l for l in sum((press(s) for s in steps), [])] + ["}"]


sh = ["#!/bin/sh",
      f"WANT={want}",
      "TIMEOUT=${TIMEOUT:-10}",
      "C=/mnt/sdcard; OUT=$C/.sfverify; LOG=$C/Logs/slot.log",
      "mkdir -p $OUT/fb; rm -f $OUT/fb/* $OUT/result.txt",
      "now() { cut -d' ' -f1 /proc/uptime; }",
      "T0=$(now)",
      "note() { echo \"$(awk -v a=$T0 -v b=$(now) 'BEGIN{printf \"%6.1f\", b-a}') $*\" >> $OUT/result.txt; }",
      "home_ip() { ip -4 addr show wlan0 2>/dev/null | awk '/inet /{print $2}' | grep -v '^10\\.42\\.'; }",
      # The role the link screen will open on: slot starts on Host and keeps the last one used.
      "role_now() { awk '/slot: boot: first frame/{r=\"Host\"} /slot: link: Host using/{r=\"Host\"} "
      "/slot: link: Join using/{r=\"Join\"} END{print r ? r : \"Host\"}' $LOG; }",
      "vs=$(cat /sys/class/graphics/fb0/virtual_size); st=$(cat /sys/class/graphics/fb0/stride)",
      "n=$((st * ${vs#*,} / 2))",
      "( i=0; while [ $i -lt 40 ]; do i=$((i+1)); head -c \"$n\" /dev/fb0 > $OUT/fb/$i; sleep 3; done ) &",
      "DUMPER=$!"]
sh += fn("open_link", ["SELECT+MENU"])
sh += fn("swap", ["RIGHT"])
sh += fn("press_a", ["A"])
sh += fn("press_b", ["B"])
sh += fn("play", play or ["sleep:0"])
sh += fn("end_link", ["SELECT+MENU", "sleep:2.5", "A"])
sh += ["""
finish() {
  kill $DUMPER 2>/dev/null
  w=0
  while [ -z "$(home_ip)" ] && [ $w -lt 20 ]; do sleep 1; w=$((w+1)); done
  if [ -z "$(home_ip)" ]; then
    note "no home address after 20 s, bringing the saved networks up"
    sh $C/System/slotlink.sh link down
    sh $C/System/slotwifi.sh up $C/Config/wifi.conf
    w=0
    while [ -z "$(home_ip)" ] && [ $w -lt 30 ]; do sleep 1; w=$((w+1)); done
    if [ -z "$(home_ip)" ]; then
      D=$C/.sfverify/nohome-$(date +%H%M%S)
      mkdir -p $D
      cp $LOG $D/slot.log
      dmesg > $D/dmesg.txt 2>&1
      ps w > $D/ps.txt
      ip addr > $D/ip.txt 2>&1
      wpa_cli -p /var/run/wpa_supplicant -i wlan0 status > $D/wpa.txt 2>&1
      wpa_cli -p /var/run/wpa_supplicant -i wlan0 list_networks >> $D/wpa.txt 2>&1
      wpa_cli -p /var/run/wpa_supplicant -i wlan0 scan_results >> $D/wpa.txt 2>&1
      cat /sys/class/rfkill/*/soft /sys/class/rfkill/*/hard > $D/rfkill.txt 2>&1
      sync
      note "saved what the Wi-Fi was doing to $D"
    fi
  fi
  note "home address: $(home_ip)"
  note "END $1"
  exit 0
}

sleep 2
ROLE=$(role_now)
note "link screen opens on $ROLE, want $WANT"
open_link; sleep 3
[ "$ROLE" = "$WANT" ] || { swap; sleep 1; }
MARK=$(wc -l < $LOG)
press_a
note "pressed A"
t=0; got=
while [ $t -lt $((TIMEOUT * 2)) ]; do
  new=$(tail -n +$((MARK + 1)) $LOG)
  if echo "$new" | grep -q 'slot: netplay: agreed'; then got=linked; break; fi
  if echo "$new" | grep -q 'slot: netplay: refused'; then got=refused; break; fi
  if echo "$new" | grep -q 'slot: link: [A-Za-z]* using' && ! echo "$new" | grep -q "slot: link: $WANT using"; then got=wrongrole; break; fi
  sleep 0.5; t=$((t + 1))
done
tail -n +$((MARK + 1)) $LOG | grep -E 'slot: (link|netplay):' | head -6 | while read -r l; do note "log: $l"; done
case "$got" in
linked)
  note "linked"
  play
  if [ "$WANT" = Host ]; then end_link; note "ended the link"; fi
  # The session is over once the link address has left wlan0 (the joiner's ends when the host
  # ends it); only then may finish() go after the home network.
  w=0
  while [ $w -lt 180 ] && ip -4 addr show 2>/dev/null | grep -q 'inet 10\\.42\\.'; do sleep 1; w=$((w+1)); done
  note "link address gone after ${w} s"
  tail -n +$((MARK + 1)) $LOG | grep 'slot: netplay: [0-9]* presents' | tail -1 | while read -r l; do note "last: $l"; done
  finish linked ;;
refused)
  note "refused: $(tail -n +$((MARK + 1)) $LOG | grep -o 'refused: [A-Za-z]*' | head -1)"
  sleep 5
  finish refused ;;
wrongrole)
  note "linking as the wrong role, cancelling"
  press_b; sleep 1; press_b
  finish wrongrole ;;
*)
  note "no link after ${TIMEOUT} s, cancelling"
  press_b; sleep 1
  finish timeout ;;
esac
"""]
open(out, "w").write("\n".join(sh) + "\n")
