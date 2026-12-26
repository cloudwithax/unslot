#!/bin/sh
# Runs the browser beside this script, for launch_frontend.sh once slot has quit for it, as it does
# for a port. `slot --browser` (crates/slot/src/browser.rs) finds the pads and keeps the volume keys.
here="$(cd "$(dirname "$0")" && pwd)"
exec /lib/ld-linux-aarch64.so.1 "$here/../slot" --browser
