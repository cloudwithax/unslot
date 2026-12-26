# Agent rules

- After every successful `cargo build`, `cargo test`, `cargo nextest` or `cargo run` in this repo, run `tools/target-cap/target-cap.sh`. It runs `cargo clean` only when `target/` is over 10 GB, so it is cheap to run every time. Skip it if the build failed.

## Cloud sandboxes (Boat)

Use a Boat sandbox for builds, tests, untrusted code, Docker, and long jobs. Never run them on this computer.

Exceptions, which do run on this computer:
- Release builds (`tools/release/local.sh`, `task release:local`): the signing key is only here and must never go to a sandbox.
- Installing and testing builds on a handheld over the local network.

To try a change to `slot` on an H700 handheld, run `task build:boat`: it builds in the `unslot-build` sandbox and writes `target-device/device-dev/slot`. Never ship that binary.

Docs: https://docs.boat.dev/llms.txt. Prices and limits: run `boat limits`; never quote prices from memory.

- Create: `id=$(boat new --json | jq -r 'select(.event=="ready") | .id')`
- One-shot job: `boat run --push . -- npm test` (new sandbox, run, cost, delete; exits with the test exit code)
- Run: `boat exec "$id" --cwd my-app "npm test"` (30 s timeout; `--timeout 0` = no limit)
- Server: `boat exec "$id" --detach "npm run dev"`, then `boat exec "$id" --status <pid>`
- Copy files: `boat push "$id" ./my-app` (git-tracked files, to /home/user/my-app) or clone the repo inside the sandbox
- Public URL for a port: `boat ssh "$id" "host 3000 --private"`
- Always pass the sandbox id. `current` does not work in a non-interactive shell.
- When done: `boat stop "$id"` (keeps the disk for at least 14 days) or `boat delete "$id" --yes` (erases it)
