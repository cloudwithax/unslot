# Changelog

## v2.22.0

- **Custom update servers**: Settings → Online → Updates → **Update Server** takes unslot's updates from another repository's releases, for trying builds in development. Type `owner/repo` for GitHub, or an `https://` link to a repository on GitHub, GitLab, Gitea or Forgejo. unslot looks there first and turns away anything that is not a repository with a release for your handheld, then warns that going back to official could break before it changes anything. BaseOS updates do not change with it.
- **Restore official updates**: the same row goes back to unslot's own releases, and offers the latest one in place of a custom build even if its version is lower.
- **Development builds are marked**: a build made with `UNSLOT_DEV=1` has black and yellow tape along the footer with `DEV BUILD` and its version.
- **Browser**: a web browser app on H700 handhelds, with the address bar on screen: move the pointer up to it with the D-pad or stick, press A, and type on a keyboard docked under the page. Its start page has your bookmarks and the pages you visited last. It keeps the Servo engine of [RetSurf](https://github.com/mxmgorin/retsurf), by mxmgorin, under unslot's own interface. Its source is at [cloudwithax/unslot-browser](https://github.com/cloudwithax/unslot-browser).
- **BaseOS updates come only from unslot's own BaseOS**: [cloudwithax/BaseOS](https://github.com/cloudwithax/BaseOS), never the original project. The original's 1.7.1 and later open only FAT32 and exFAT, so a card flashed from an unslot image, whose unslot space is ext4, stops at `WRONG CARD FORMAT`, and earlier unslot versions downloaded that update by themselves. unslot's builds open ext4 too and have a fourth number in their version, as `1.7.2.1`.
- **Waiting updates from the original BaseOS are set aside**: any other `.bosupd` at the root of the card is renamed `.bad` when unslot starts, restarts or shuts down, so BaseOS does not install it.
- **Card images are made from unslot's own BaseOS**: `tools/image/build.sh` pins 1.7.2.1 instead of taking the original project's latest release.
- **DS shoulder buttons and menu**: L and R reach DS games, which had lost them to unslot's picture size, and Select + X opens DraStic's menu, or PPSSPP's in a PSP game, instead of unslot's Core Options (#17).
- **The only game on a card can be left**: with one game on the card, Exit Game is in the menu and holding Menu goes back to the shelf, where Settings and Power are. The card still starts straight into the game (#11).
- **PortMaster ports get their controls back**: the SDL they run on turned away the handheld's own pad and every other controller, and never read the keyboard gptokeyb types on for ports that are played with keys (#14).
- **DraStic's own menu answers at once**: each press in it took up to four seconds.
- **PPSSPP's own menu is shown whole**: Select + X showed only the middle of it on every screen taller than the PSP's, with Continue and Settings cut off.
- **Groundwork for shelf's own OS**: a signed OS image at the card's root, known by its header and not its name, is checked and handed to the migrator inside it at the next start. No such image exists yet.

## v2.21.1

- **H700 bundled cores glibc compatibility fix**: replaced the 22 bundled libretro cores (`snes9x`, `pcsx_rearmed`, `fbneo`, `mame2003_plus`, `picodrive`, `stella2014`, `handy`, `gearsystem`, `gearcoleco`, `gw`, `a5200`, `bluemsx`, `dosbox_pure`, `mednafen_pcfx`, `mednafen_supergrafx`, `mednafen_vb`, `neocd`, `puae2021`, `px68k`, `retro8`, `scummvm`, `tic80`) that libretro's buildbot shipped against GLIBC 2.38/2.39 in v2.21.0 (which failed to load on BaseOS's glibc 2.35). `core:fetch` now pulls all 41 bundled cores from unslot's pinned Cortex-A53 `a133p-cores` release (compiled against glibc 2.23 with static libc++), and `tools/release/check-h700.sh` and `tools/cores/mirror.sh` now enforce BaseOS's glibc 2.35 / `GLIBCXX_3.4.30` ceiling before anything can ship.

## v2.21.0

- **BaseOS 1.6.0 compatibility (PortMaster & deferred Wi-Fi)**: `launch_frontend.sh` and `PortMaster/control.txt` now probe real writeability on read-only root filesystems (instead of BusyBox `[ -w ]`), route PortMaster through `$XDG_DATA_HOME` and `/tmp/unslot-roms/ports -> $SD/Ports`, and fall back `HOME` to `/tmp/unslot-home` when `/root` is read-only (fixing ports like Stardew Valley that create `$HOME/mono`). `slotwifi.sh` now waits up to 20 s for `wlan0` so cold-boot Wi-Fi connects cleanly alongside BaseOS 1.6.0's deferred `8821cs.ko` load.
- **Stick LED controls, visual color picker & custom cycle editor**: added **Stick LED** controls under Settings → General for Anbernic H700 devices with RGB stick rings (RG CubeXX, RG40XX H, RG40XX V) and TrimUI A133P devices (Brick, Brick Pro, Smart Pro), including **Rainbow**, **Cycle**, **Solid**, **Breath**, **Pulse**, **Reactive** (smooth per-LED directional wave following each thumbstick), and **Custom Cycle** modes. Press **A** on **Stick LED Color** for a live HSV color picker with glowing ring preview, or open **Stick LED Sequence** under **Custom Cycle** to add, edit, reorder, and remove 2–8 color stops.
- **Music Player overhaul**: cached ID3/Vorbis/FLAC tag indexer for large libraries, Likes, custom and `.m3u`/`.m3u8` Playlists, Shuffle & Repeat (Off/All/One), Play Next / Add to Queue, Last.fm-style listening Stats (All time / 30d / 7d top artists, tracks, albums & play counts), library Search, and crisp SDF vector transport icons.
- **RetroAchievements fix on GBA/NES**: disabled `rc_client` background memory reads and deferred `cheevos.idle()` until core memory is mapped so achievements are no longer falsely disabled as invalid addresses on GBA/NES.
- **Top-level in-game Cheats menu & native sub-page layout**: promoted **Cheats** directly into the top-level in-game Menu (with **X** All Off, active count, Up/Down hold repeat, and a clear path/upload guide when no `.cht` file is present for the game), and fixed in-game sub-pages (`Cheats`, `Controls`, `Save Backups`, `Shader Parameters`, `Cast`, `Core Options`) to keep native panel resolution (`720×720` on RG CubeXX) instead of letterboxing to `720×480`.
- **TrimUI A133P polish**: hid the BaseOS-only **Boot Logo** setting on `a133p` builds.

## v2.20.0

- **Cart Studio & inline search**: onboard Cart Studio across all 56 systems lets you switch between ScreenScraper cart renders and custom-coloured shells, finishes and labels, browse by carousel/list/grid, filter live with an inline keyboard drawer (`X`), and see clear error messages when ScreenScraper or libretro-thumbnails fail to find art.
- **Cheats**: RetroArch `.cht` cheat files in `Cheats/<Folder>/` (with Sort for Me routing in Upload from Phone), an in-game Gameplay → **Cheats** page when present, per-game persistence in `Config/Cheats`, and automatic disabling in Hardcore RetroAchievements.
- **ROM soft-patching**: place an `.ips`, `.bps` or `.ups` patch beside a cartridge ROM in `Games/<Folder>/` to apply it in memory on load without touching the ROM, with BPS/UPS CRC verification before launch.
- **Automatic save backups**: copies each libretro game's existing battery save into `Saves/<Folder>/.backups/` before launch (keeping the newest five distinct copies) with an in-game **Save Backups** restore page that restarts the core cleanly.
- **Game Info page**: Game Art stores ScreenScraper metadata (year, genre, developer, publisher, players, synopsis in your preferred region/language) in `Labels/<Folder>/Info/<game>.txt` alongside labels, and tapping **B** on the shelf opens a paged Info screen with total playtime.
- **Hide a game & Random game**: hold **B** on the shelf to hide/unhide entries (`Config/hidden.txt`), toggle **Show Hidden Games** under Settings → General, and jump to a random visible game from Search (`X` on results or Done on an empty search).
- **Time Zone & Release Notes ("What's New")**: Settings → General → **Time Zone** picks region and city via BaseOS 1.5+ `timedatectl` and updates local time immediately without restarting; Updates now shows **What's New** release notes before installing and displays a one-time summary on first boot after updating.
- **Phone page downloads & scrubbed logs**: Upload from Phone now works in both directions, streaming a `/backup.zip` of `Saves/`, `States/` and non-secret `Config/` (with sign-ins, Wi-Fi passwords, VPN/Syncthing keys and `kiosk.conf` withheld), listing screenshots newest first to download, and exporting a credential-scrubbed `/logs.zip` with device diagnostics.
- **Show FPS & BIOS checklist**: Settings → Gameplay → **Show FPS** draws a live `actual / target` frame counter over libretro games, and Settings → Online → **BIOS** lists required and optional BIOS files for every system on the card.
- **Custom libretro cores & unified core picker**: generic `.so`/`.zip`/`.tar.gz` external libretro core installation with ELF64/aarch64 and symbol validation, plus a unified core list across all systems (replacing the two-socket GBA chip board so armGBA and custom cores are easy to select).
- **KNULLI / RetroArch save state importer**: automatically imports `.state`, `.state1`–`.state9`, and `.state.auto` files dropped into `Saves/<Folder>` or `States/<Folder>` on boot and moves originals to `States/<Folder>/Imported`.
- **Global screenshots & flipping About sticker**: global PNG screenshot capture into `Pictures/` (Gallery), and pressing **X Flip** on About flips the device sticker over to show live System Info on the reverse.
- **Automatic BaseOS updates, SSH key persistence & diagnostics**: card images always build on the latest BaseOS release, unslot automatically fetches newer BaseOS `.bosupd` updates in the background for next-boot installation, root SSH `authorized_keys` survive BaseOS updates via `/data/dropbear/authorized_keys`, and launch failures (including Nodosumi crashes) surface explicit error panels and diagnostics.

## v2.19.0

- **H700 XX PSP performance fix**: `libunslot-ppsspp.so` now gates its offscreen `EGLPbufferSurface` redirection to Imagination PowerVR GPUs (TrimUI A133P only) instead of enabling it on ARM Mali-G31 (H700), where `glReadPixels` from a Pbuffer stalled for ~166 ms/frame (~2.4 fps). On Mali, readback also uses `GL_BGRA_EXT` directly when advertised, bringing God of War: Chains of Olympus from 2.4 fps to 22.6 fps on H700 XX devices (31% faster than v2.17.0).
- **Eliminated core audio pitch-up / speed-up spikes**: removed the `Level::FULL_MIN = 0.95` (+5.26%) dynamic rate control cliff and clamped audio trim strictly to inaudible `±0.5%` with 10× lower jitter; moved UI and cart SFX into a separate overlay mixed inside `Ring::fill()` so they never inflate the game queue or drop game audio; made slow ALSA `open_pcm()` wake-ups (~246 ms on H700) non-blocking while keeping the ring centered at target and resetting `Pacer`; and primed silence while resetting DRC and frame deadlines on launch, unpause, fast-forward/rewind exit, load state, and `av_info` changes.
- **Playtime screen redesigned to match the native UI**: Playtime now uses `slot`'s transparent `ListPage` layout with monochrome selection pill, share bars, `1 of N` paging, and shrunk cart/disc art down the left side matching Search.
- **Restyled built-in apps & alphabetical settings**: Files, Books, Manuals, Gallery and Music are restyled on the Gallery's desk look and scaled cleanly for every screen size; every settings page now lists switches and pickers A to Z first, followed by submenu and action rows.
- **USB-C audio adapter support**: plays audio through a plugged-in USB-C audio adapter automatically, ahead of HDMI and the built-in speaker (after Bluetooth headphones).
- **Two-player Wi-Fi netplay across all 2P systems**: two-player netplay on every system with a second controller, over the same Wi-Fi link the Game Boy Advance uses: each device runs the same core, one pad each, host as player 1 and joiner as player 2, stepped together a few frames behind, with the host's machine sent to the joiner at the start. NES and Famicom Disk System (FCEUmm), SNES (Snes9x), Genesis (Genesis Plus GX), Master System, SG-1000, Sega CD and 32X (Genesis Plus GX, PicoDrive), PC Engine, PC Engine CD and SuperGrafx (the Beetle PCE cores), Arcade, CPS-1/2/3 and Neo Geo (FinalBurn Neo, MAME 2003-Plus, MAME 2003), Neo Geo CD, Atari 2600, 5200 and 7800, ColecoVision, Intellivision, Odyssey² and MSX; each system's `Spec::netplay` and each core's `Core::netplay()` decide. Hold SELECT and press MENU in a game for Host and Join. Before anything is sent, the two check they run the same protocol, core and version and the same game file (its length and CRC32), and refuse with a toast saying which differs. While playing, the two machines' memory is compared every three seconds; a pair that has drifted apart is put back together from the host's machine, and one that will not stay together is unplugged. A menu on one device does not pause the other. `Logs/slot.log` reports a session as `slot: netplay: N presents, M stalled, … C desync checks, R resyncs`. PlayStation is left out, and so is PicoDrive's Genesis: on two H700s their games parted again within seconds of every resync, PCSX ReARMed's because its DynaRec runs a block in the interpreter while a thread compiles it, so how far a frame gets hangs on the clock.
- **About support panel & storage meter**: About shows a support panel under the sticker: the installed release (`System/version`), the handheld and its chip, BaseOS or the TrimUI firmware with the kernel release, the hostname, the Wi-Fi address, the battery with its charging state, and a meter of how much of the card is used ("13.6 GB of 56.9 GB used"). The readings refresh every two seconds while About is open. Free-space checks for ports, file copies and uploads share the same `statvfs` helper (`crates/slot/src/disk.rs`).
- **Shelf letter picker**: hold Left or Right on the shelf for three seconds and the carts fade into a blurred copy of the wallpaper, under a frosted glass box of every letter on that shelf in Open Sans Light (`crates/slot-ui/assets/light.ttf`), `#` first and then A to Z, with the selected game's letter lit. The d-pad moves between letters, A jumps to the first game under that letter, and B or Menu closes the box where the shelf was. Left alone for ten seconds, it closes by itself.
- **Flat-battery clock recovery**: the clock survives a battery that goes flat. slot writes the last time it is sure of to `Config/clock`, every ten minutes, when you set the clock, on sleep and before a restart, power off or reload, and a boot that comes up at 1970 or at the firmware's build date is put back from it, system clock and RTC both, instead of asking for the date again. A clock put back that way is behind by however long the handheld lay dead, so the first time the Wi-Fi is up slot settles it from the `Date` header of a plain HTTP reply through curl — plain HTTP so a clock far behind cannot fail TLS certificate checks. A clock you set by hand is never overridden. On the TrimUI A133P a drained battery took the clock with it; on the H700, whose RTC keeps time, nothing changes.
- **PSP UMD spin & fade**: a PSP game's UMD spins its disc inside its still caddy once it seats, and the screen fades to black before PPSSPP starts, as on the other disc systems; the game opens out of black instead of cutting in over a frozen caddy.
- **Update verifying indicator & fixes**: update downloads no longer fall back to 0% once the file is in. The download's progress holds while the pack is moved into place, then the row says Verifying, with a three-dot throbber, while the pack's signature and checksum are checked, then Ready to install. A BaseOS download keeps the handheld awake too.
- **Wi-Fi, achievements, and GB link fixes**: Wi-Fi recovers automatically after a cancelled or failed link session; ejecting a game while its RetroAchievements are still loading cancels the load cleanly instead of crashing; and Game Boy / Game Boy Color games now report no link support across every core instead of opening an unusable link screen.

## v2.18.1

- **RetroShelf linking & device slug fixes**: `POST /api/syncClient/completeLink` now sends a supported RetroShelf `platform` value (`nextui` on TrimUI A133P and `anbernic` on H700, identifying unslot in `metadata`) instead of `"linux"`, which RetroShelf rejected with `Input validation failed`. Also added `trimui-brick-pro` (`brickpro`) and `trimui-smart-pro` (`smartpro`) slugs, fixed the canonical Anbernic slugs for RG34XX SP / RG SP (`anbernic-rg-34xxsp`), RG35XX Pro (`anbernic-rg35xx-pro`), RG40XX H (`anbernic-rg-40xxh`) and RG40XX V (`anbernic-rg-40xxv`), and dropped unprovable wall-clock `ageSeconds` and undocumented `hasMore` from `syncSessions`.

## v2.18.0

- **Hardware S3 deep sleep + RTC auto power-off on TrimUI A133P**: while sleeping on the Brick, Brick Pro and Smart Pro, `slot` releases ALSA, touches `/tmp/system_suspend`, programs `/sys/class/rtc/rtc0/wakealarm` for the configured `Power Off After` timer (or clears it when set to `Never`) and enters hardware Suspend-to-RAM (`mem`), retrying/quiescing `wlan0` if `xradio_wlan` reports `EBUSY`. An RTC alarm wakes the handheld silently (backlight off), saves emulator state/playtime to the card and powers off cleanly; a Power press wakes straight back into the game with a 600 ms power-tap grace window, and non-power wakes (such as plugging in USB) return quietly to sleep.
- **Flicker-free, fast PSP & DS launch/exit**: `libunslot-ppsspp.so` now redirects PPSSPP onto an offscreen `EGLPbufferSurface` when bridged into `slot`, eliminating PowerVR `/dev/fb0` tile flashing on the Brick Pro. Both PPSSPP and DraStic now exchange transient savestates (`.ppst`/`.dss`) and DraStic's `unzip_cache` through RAM tmpfs instead of synchronous FAT32 SD writes, PPSSPP boots straight into resume states via `--state=`, launchers cache tmpfs symlinks and `exec` directly, and `bridge.h` clears `LD_PRELOAD` for child subshells — cutting Brick Pro PSP launch from ~4.4 s to ~1.3 s and exit from ~3.5 s to ~0.44 s. Non-Splore native PICO-8 launches also `exec` directly.
- **Exact content frame rate pacing by default**: every core is now paced at its own exact content refresh rate instead of locking to the panel refresh, fixing cores running slightly fast with sharp/high-pitched audio.
- **Hide or show any shelf**: under Settings → Screen, every shelf (including Ports and Apps) shows `SHOW` / `HIDE`; press `X` to hide or show a shelf (`hide_shelf_<key>=1` in `slot.state`) and `A` to open a console's screen settings. Long platform names auto-fit clear of the `SHOW`/`HIDE` column, and the footer keeps `HIDE (X)` / `SHOW (X)` beside `OPEN (A)` on the right wing so the centre cartridge bay stays clear.
- **Redesigned App carts**: built-in app carts (Files, Books, Manuals, Gallery, Music) now use an NES-grey cartridge shell with Nerd Font icons instead of bright coral text-only labels.
- **PICO-8 input & Splore reliability (#6)**: patched `fake-08` (`cores/fake08/latch-input-until-read.patch`) to poll every frame and latch button presses across 30 FPS yield frames, added tap latching in `slot` and overlapping evdev deduplication in `input/device.rs`, silenced duplicate SDL keyboard/joystick polling in `tools/pico8/sdl.c`, and ensured execute bits on PICO-8 and `wget`.
- **PortMaster runtime & permissions hardening**: `launch_frontend.sh` restores execute bits on bundled PortMaster binaries and ensures `HOME` is set; `port_runtime.rs` falls back to scanning port scripts for runtime references when `port.json` lacks them, and image builds verify bundled executable bits.
- **Configurable ScreenScraper artwork region (#8)**: `Config/screenscraper.conf` accepts an optional `region=` setting (single region or comma-separated priority list, e.g. `region=eu,us`) tried ahead of the default fallback order (`wor`, `us`, `eu`, `ss`, `jp`).
- **Overlays packaging & deployment checks (#7)**: `task deploy:device` pushes `System/overlays`, and release/card/image checks verify per-system overlays for all three screen sizes are present.
- Playtime tracking and RetroShelf sync. Every game you play — across every system, including DS, PSP and PICO-8 — is timed automatically while actively playing (paused menus, overlays and sleep do not count), checkpointed every minute and saved in `Config/playtime.json`. A game's total playtime shows beside its name on the shelf once played, and a new **Playtime** screen in the menu shows overall totals and every played game ranked with system badges, share bars, play counts and last-played dates; press Y to cycle Most played / Recent / A-Z, A to jump straight to that game on its shelf, or X to open **RetroShelf**. Under Settings → Online → **RetroShelf**, link the handheld by scanning a QR code (or entering the code at `retroshelf.org/link`) to sync completed sessions automatically when online — including ROM MD5 hashes for exact game matching — with credentials kept in `Config/retroshelf.conf` and offline sessions queued until Wi-Fi is back.
- File sharing advertises named streams (`streams_xattr` over `xattr_tdb` in `/run`, bundled from spruceOS's Samba VFS modules), so clients that require `FILE_NAMED_STREAMS` — such as the iOS and iPadOS Files app — no longer open the card read-only, while continuing to work on FAT, exFAT and ext4 cards without writing sidecar files to the card.
- The built-in apps each have a screen of their own instead of sharing the settings list. Files is a file manager with breadcrumbs, file icons, sizes, dates, free space and an actions menu on X to copy, cut, paste, rename, delete or make a new folder (leaving `System` untouched). Gallery shows a 4×3 thumbnail grid and a full-screen picture viewer where A hides the overlay; videos show an on-screen bar with title, progress, duration and pause state while paused or after a button press. Books and Manuals open as a 6×2 shelf of covers with reading progress, and the reader sets text on a warm paper page with L1/R1 jumping ten pages. Music splits into a now-playing pane with embedded or folder cover art, tags, progress bar and transport icons beside the track list. B steps up a folder before leaving an app.
- Upload from Phone sends any file, or a whole folder, not just games. Sort for Me, the default, puts a game on the shelf of the one system that takes it, music in Music, books in Books, pictures and videos in Pictures and anything else in Downloads, keeping the folders they came in; or walk the card's folders on the page, make a new one, and send there. A file the card has no room for is turned away before it is written.
- PlayStation games have their memory cards again. slot answered a core asking for an option it had never set with nothing, where RetroArch answers with the option's default, and PCSX-ReARMed took no answer to mean no memory card in either slot, so no game could save and nothing was written to Saves/PS. A core now gets the default it declared for every option slot leaves alone.
- A core that hangs no longer hangs slot with it. Retro8 never comes back from the first frame of some PICO-8 carts, such as 4 Giga Boss Fights, and Exit Game or a held Menu then waited on it for good, with the screen on and every button dead; a forced power-off left the cart in, so it hung again at the next boot. Now a core that has not come back from a call in 30 seconds is left where it is: its cart comes out with the alert of a game that would not open, and slot starts again on the shelf, as nothing else frees the core. fake-08, PICO-8's default core since v2.17.0, plays 4 Giga Boss Fights.

## v2.17.1

- TrimUI A133P only: DraStic and PPSSPP run inside slot, with its in-game menu, states and Exit Game. v2.17.0's A133P card carried their shims from an `a133p-cores` built before `tools/bridge`, so each emulator drew straight over slot's last frame and Menu never reached slot. The release now refuses a shim without the bridge (`tools/a133p/check-card.sh`).
- A release for the A133P alone is built by the `release-a133p` workflow, on the newest release's H700 tree instead of a new one, with a prebuilt cargo-zigbuild and a cached cargo.

## v2.17.0

- PICO-8 carts play in fake-08 by default, built from source with slot-pico's patches so a save state keeps the cart's Lua (`task core:fake08`); Retro8 is still a choice under Core.
- Your own PICO-8 plays carts too, and opens Splore. Copy the Raspberry Pi zip you bought from Lexaloffle into `BIOS/PICO-8`, and a Splore card goes on the PICO-8 shelf, with PICO-8 as a third choice under Core. Its 32-bit SDL is BaseOS's, which was built without haptics, so slot preloads `System/pico8/libunslot-pico8.so` (`task pico8`), which leaves them out of what PICO-8 asks for. A 64-bit-only install (`pico8_64`) gets `libunslot-pico8-64.so` instead. Splore downloads through a `wget` slot gives it that calls curl, over whatever Wi-Fi is already on. PICO-8 keeps its settings, saves and Splore's downloads in `Saves/PICO8`, and screenshots go to `Screenshots/PICO8`.
- Carts you favourite in Splore go on the PICO-8 shelf when it closes, named as Splore shows them: Splore's own copy, or the BBS's when Splore never downloaded it. Each goes on once, so one you delete stays deleted (`Config/pico8_favourites.txt`).
- PICO-8 carts have a cart of their own, modelled on the printed carts PICO-8 fans make, with the name printed on the strip under the label in PICO-8's own letters. A cart's label is drawn from the cart itself, a `.p8`'s `__label__` or a `.p8.png`'s picture, and the shelf leaves `.p8` off a `.p8.png`'s name.
- Ports have a shelf of their own, beside Apps, each one a disc, as most of them are PC games that came on CD. A port's label goes in `Labels/PORTS`, named as the shelf names it. A Kiosk Mode game rule that named a port under Apps names it under Ports now, so set it again.
- DS games show their two screens stacked, top over bottom, by default, filling the screen top to bottom at their own shape. A card that already has DraStic's settings in `Saves/NDS/config/drastic.cfg` keeps its layout, which DraStic's own menu (Select + X) changes.
- DraStic, PPSSPP and your own PICO-8 run inside slot as its own cores do. slot starts the emulator with its shim preloaded (`tools/bridge/bridge.h`), and the shim hands over each frame's picture and sound and takes the pad. So the in-game menu is the same as over any other game, with all its rows and animations: States, Settings with Screen and Gameplay, Cast and Exit Game. Shaders, bezels, the volume keys, Select + R1 / L1 saves and loads, and the resume state at launch all work as they do for other cores. A DraStic or PPSSPP state is the emulator's own state file, kept in slot's state ring. DraStic is given a frame's worth of sound after each frame, which it waits for before it draws the next, so its saves, loads and resume states no longer stall and fail. slot learns which file PPSSPP saves a game's state to from the first save, and keeps it in `States/PSP/.<game>.unslot`. PICO-8 keeps no states. PPSSPP's controls.ini gets F2 and F4 bound to Save State and Load State alongside your own keys. The old way, where slot quit for DraStic and PPSSPP and drew its own volume bar and menu over them, is gone, and with it `slot --drastic`, `--ppsspp`, `--drastic-menu` and the `UNSLOT_VOLUME` file the shims read.
- RomM, under Settings → Online, is a client for your own [RomM](https://github.com/rommapp/romm) server. Type the server's address, then Sign In shows a code to scan: approving it in RomM on your phone signs the handheld in, with no password typed on it. Library lists the systems on the server that unslot plays, each with its games; A fetches a game into `Games/<system>`, and it goes on the shelf when it is done. A game of many files goes in a folder of its own, with an `.m3u` of its discs where it has none. Game Art can come from unslot, as before, or from RomM, which then gives each game its RomM cover as its label, for games fetched and for games already on the card, and Find Missing Art and Art While Asleep ask RomM too. Names and ratings still come from unslot's own sources. Games sent to the handheld from RomM's web page land on the shelf by themselves within half a minute while it is awake and online, and RomM is told how each went. A zipped game for a system that plays no zips is unpacked, and a game unslot cannot play is never left on the card. Save Sync keeps each game's battery save in step with RomM on the same `autosave` slot Grout uses, so saves cross with Grout handhelds: at boot, after each game is ejected, and on Sync Now, never while a game is out. Of two saves changed apart, the newer wins and the other is kept in RomM's history, and a save fetched from RomM sets the game's resume aside, as it would put the old save back. DS, PSP and PICO-8 saves stay out of it, as their emulators keep their own. Save Sync and Syncthing turn each other off, as both would change the same saves. The server, sign-in and choices are kept in `Config/romm.conf`. Tested against RomM 5.4.1.

## v2.16.0

- The on-screen keyboard is upstream slot's, with its General, Host and Numeric layouts; B deletes and Y cancels. PIN and password fields show bullets instead of what was typed.
- Custom shaders' `#pragma parameter` lines are read, so a single-pass shader's parameters can be changed under Settings → Screen → a console → Shader Parameters, or from the in-game Screen page. Values step with Left and Right, are kept per shader in `Config/Shaders/`, and a preset's values are its defaults. The row is hidden while the shader has no parameters.
- Scale and Stretch for Game Boy, Game Boy Color and Game Boy Advance, ported from upstream slot. On 4:3 panels such as the RG35XXSP, Fit fills the screen's height with a bezel down each side, and Integer keeps whole-pixel steps; built-in GB and GBC bezels ship for Fit and Integer. A choice that would draw exactly as another is not offered, and neither is Scale under a bezel that places the game in its own window, as an overlay of no `_fit` or `_integer` name does.
- Kiosk Mode, under Settings → General, locks the handheld to chosen systems and games behind a PIN (the default) or a password, and survives a restart (`Config/kiosk.conf`). Menu on the shelf asks for the PIN or password; in a game it leaves the game. Games can be capped by ESRB rating from libretro-database and ScreenScraper, with unrated games locked out until rated by hand. Files is hidden while locked, ports are held to the same rules as unrated games, and DraStic's own menu is unbound for the session.
- A RetroAchievements Trophy Room under Settings → Online, drawn like the shelf. Choosing it returns to the shelf for a beat, the carts duck under the bottom bezel and come back up in front of your wallpaper, dimmed and blurred, with a stage light from above on the cart in hand: one per game on your card that has achievements, named where the shelf names its own, with the trophy each has earned. A goes into a game, a carousel of its trophies in the same light, each named with its description and points; Start shows every trophy in the scope the same way, Left and Right walk it (L1 and R1 ten at a time) and B steps back. It reads the achievements already cached on the card, and shows one system, a chosen set of games (`Config/trophies_set.txt`), all games, or all systems.
- Every system now has a Stretch row under Settings → Screen → that system, and in the in-game Screen page: Classic keeps the picture's own shape, and Full Screen stretches it over the whole screen, Dreamcast included. It is kept per system (`stretch_<system>` in `slot.state`), and the Bezel row is hidden while a system fills the screen, as there is no room left for one. Game Boy and Game Boy Color keep their own Stretch choices, saved under the same keys as before.
- TrimUI A133P: an update installs on firmware with no `unzip`, which TrimUI's has none of: slot unpacks the pack itself (`slot --unzip`) wherever `unzip` is missing.
- A core downloaded under Settings → Online → Cores that the handheld's firmware cannot load is not kept, and the page says what it needs: libretro builds them for the H700, and on a TrimUI Nestopia wants a newer libstdc++ (`GLIBCXX_3.4.29`) than the firmware has.
- TrimUI A133P cards carry PortMaster's `zip` and OpenAL from Ubuntu 20.04, which the firmware's glibc 2.33 loads; the 22.04 builds the H700 ships need 2.34.
- Syncthing's conflict copies of a game (`name.sync-conflict-…`) no longer show up on the shelf as a second game.
- TrimUI A133P cards come with each release: `unslot-<version>-a133p.zip` for a new card and a signed `unslot-<version>-a133p.pak`, which the updater on a TrimUI looks for. The release builds them from the H700 tree, its A133P slot and the A133P's own cores, mGBA, DraStic and PPSSPPSDL, which the `a133p-cores` workflow builds into a prerelease of that name. It checks that every core, DraStic, PPSSPP and the shims load on the firmware's glibc 2.33 and GCC 10 libstdc++.
- An update keeps `System/Cache`, the shelf's drawn labels and the scraper's databases, which every entry checks against what it was made from: a TrimUI with 2,000 labels drew them all again after each update.
- PSP in standalone PPSSPP starts again after a crash or a forced quit: PPSSPP kept a note that its OpenGL had failed, and never tried it again, and believed a second copy was running, with no sound. Both are cleared before each game.
- PSP runs in standalone PPSSPP-SDL `v1.20.4` instead of the libretro core, built for the H700 against DraStic's SDL with tuned settings (`task ppsspp`), and for the A133P against its own PowerVR SDL2 (`task ppsspp:a133p`). Menu opens slot's menu over the game and Select + X opens PPSSPP's own. Saves the libretro core kept in `Saves/PSP/SAVEDATA` move to `Saves/PSP/ppsspp/PSP/SAVEDATA` on first launch; savestates live in `States/PSP`.
- PSP runs on the TrimUI A133P's PowerVR, where it could not before. PPSSPP loads every OpenGL ES 3 entry point with `eglGetProcAddress`, and PowerVR's EGL answers only for what extensions add, so the first one it called was a null pointer and PPSSPP died in its GL init; the A133P build's `tools/a133p/ppsspp-gles-proc.patch` falls back to the library's own `dlsym`, as SDL does. Bomberman plays at a locked 30/30 (100% speed, 1x resolution) on a Brick Pro.
- PSP on the TrimUI A133P shows its picture, where the panel stayed black with the sound playing. The A133P's display layer blends by each pixel's alpha, and PPSSPP leaves alpha at 0, so its frames were drawn fully transparent; the A133P build of the PPSSPP shim (`-DUNSLOT_OPAQUE_SWAP`) fills alpha with 1 before each swap. The H700's shim is built without it.
- God of War: Chains of Olympus no longer crashes back to the shelf about ten seconds in on the TrimUI A133P. PowerVR lists `GL_EXT_copy_image`, so PPSSPP copied framebuffers with `glCopyImageSubDataOES`, a pointer only its Android build fills in; `tools/a133p/ppsspp-gles-proc.patch` now loads it from the EXT or GLES 3.2 name. It runs at about two thirds of full speed in play on a Brick Pro, with cutscenes at full speed; the A133P's CPU is the limit.
- The A133P's PC-FX core builds on GitHub's x86 runners: beetle-pcfx turns on its x86 assembly from the build machine's `uname -p`, so `tools/a133p/cores.sh` builds it with `IS_X86=0`.
- The brightness keys no longer turn the backlight off. The lowest of their ten backlight steps wrote 0, which is the screen off, so every level in the bottom half of the bar was black, the six dimming steps included; they now stop at the lowest lit step and dim the picture from there, and a `brightness=0` in an old `slot.state` loads as that step. The backlight's range also runs from 35% to full where it ran from 3%, in even steps.
- No game has the AGS-102 frame unless it is picked. It was every system's frame on a 4:3 panel until another was chosen; now a Game Boy or Game Boy Color game starts with its own built-in frame where there is one for it (Fit and Integer) and every other game with none. AGS-102 is still offered under Screen → a console → Bezel, and is saved per console as `sp-frame`. A card that saved the old default (`bezel_gba=ags-102`) reads as unpicked, as it cannot be told from a choice.
- Leaving the in-game menu moves the bottom bezel and the menu panel away together, where the panel used to vanish a beat before the bezel slid, and the bezel no longer jumps up into the picture on a game with its own bezel as the menu closes.
- Virtual Boy runs on the RG CubeXX and other devices with no `libGL.so.1`: BaseOS has only GLES, so Beetle VB failed to load and slot ran its built-in test pattern, a scrolling rainbow with a tone. The card now carries a `libGL.so.1` (`task glshim`, built from `tools/glshim/libgl.c`) that forwards the dozen calls the core makes to `libGLESv2`, and the launcher puts `System/lib` on the loader's path. slot also logs each core's video size and format once. On a device, a core that will not load now ejects the cart with the alert of a game that would not open, where it used to run the test pattern as if it were the game (the log says why).

## v2.15.0

- Sound is paced by the output thread again on a device whose ALSA `plug:default` ends in dmix: TrimUI's firmware gives it a 170 ms ring, so slot's writes returned at once, its own 66 ms queue drained between them, and the rate control that keeps that queue at its target played the sound up to 1% fast to refill it, heard as a warbling, sharp pitch. Each write now waits out its own period. Over two-minute Crazy Taxi 2 drives on the Brick Pro the sound's rate measured -0.04% on average with peaks of +0.99%, against +0.42% and +10.5% before, with the queue holding its target instead of slamming between empty and full. The codec's clock itself is accurate: 60.28 s measured for 60 s of audio.
- Nodosumi `v1.4.0` ships for Dreamcast (`core:nodosumi` fetches it for H700, and A133P builds pin it): the A64 JIT predicts and inline-links each indirect branch's first target, the sound CPU runs in 1 ms quanta, and GLES 3.0 entry points and FBO attachments work cleanly.
- The sound-rate controller may quicken a nearly full queue by up to 5% (`Level::FULL_MIN`) so a full queue no longer holds up the next frame.
- On a 4:3 screen the shelf and menus keep their whole 720-wide layout, with room above and below as on the RG CubeXX, instead of a 640-wide middle that cut off the carts and names at the sides. This is every 4:3 panel: the 640x480 RG35XX family as well as the 1024x768 Brick.
- A GPU core running in slot's core host leaves its frames in ION buffers, and slot draws them directly as EGL images (`EGL_LINUX_DMA_BUF_EXT`) where supported instead of copying each frame twice; cores/drivers without shared buffers or frame blending fall back to copying as before.
- A port to TrimUI's A133P handhelds, the Smart Pro, Brick and Brick Pro, on their stock firmware, built with `task dist:a133p` (verified on the Brick Pro, including Crazy Taxi 2 benchmarks and live play; Smart Pro and Brick untested). See `ports/a133p/README.md`.
- Ships Mozilla's CA certificate bundle in `System/ssl/ca-certificates.crt` and exports `SSL_CERT_FILE` / `CURL_CA_BUNDLE` when the firmware has no `/etc/ssl/certs/ca-certificates.crt` (such as TrimUI's stock firmware), so HTTPS works for updates, art scraping, RetroAchievements, PortMaster runtimes and Syncthing.
- While asleep (`Doze`), `slot` stops 60 Hz GPU rendering and buffer swaps after presenting one black frame, polling input every 50 ms until wake or `Power Off After`; A133P radio/kernel debug traces are gated behind `System/trace-radio.on` so normal runs do not rewrite the SD card every few seconds.
- Update packs carry the chip they are for (`unslot-<version>-a133p.pak` on A133P, `unslot-<version>.pak` on H700), installed by `card/update/install.sh` (which also works without `sort -V`), and `coresave.sh` finds the card from its own path.
- GPU-core and DraStic menu children self-launch correctly through a versioned glibc loader such as `ld-2.33.so`.
- A133P Dreamcast tuning (`cpus.rs` thread placement and `SCHED_RR` priority 10, `thermal.rs` 75 °C passive trip while Nodosumi runs with `System/dc-thermal-stock.on` opt-out), ftrace recording (`System/trace-ftrace.on`, `System/trace-ftrace-fine.on`), and `tools/a133p/ct2-bench.sh` / `pcsample`.

## v2.14.0

- Sleep After and Power Off After under Settings → Power. Sleep After (Off by default, or 1, 3, 5 or 10 minutes) puts the handheld to sleep after that long without input, on the shelf, in menus or in games, as a tap of Power does: the game is saved and its cart stays in. Link sessions, Gallery videos, playing music, casting and downloads keep it awake. Power Off After sets how long it stays asleep before powering off: 1, 3 (the old fixed time, and still the default), 5, 10 or 30 minutes, or Never.
- Hostname under Settings → Network names the handheld on the network. It checks the name as BaseOS does and saves it in `baseos.conf`, changing only that line, even when unslot runs from TF2. The new name is used from the next restart.
- Boot Logo under Settings → General, after Theme, chooses unslot's logo, BaseOS's original, or a PNG, JPEG or BMP from the new `Bootlogos/` folder. Pictures larger than the screen are scaled down to fit, centred on their top-left pixel's colour, and installed in the background. Upload from Phone takes a Boot logo too, up to 8 MiB, and selects it when it arrives.

## v2.13.1

- Google Cast discovery listens for multicast and unicast DNS-SD replies, collects records split across packets, and asks for missing service and host records. It keeps listening throughout a simultaneous Wi-Fi Direct search: the two handheld interfaces share a radio, and the old three-second Cast search could finish before replies got through.
- Miracast keeps the discovery supplicant and its peer cache for up to a minute while a TV is picked, then hands it directly to the connection. Previously connecting restarted discovery and could report that a TV just listed was gone.
- Google Cast uses a 480-line stream budget instead of growing a square 720-line canvas to 1280x720, which H700's software encoder could not keep up with at 60 fps. Cast and Miracast scale the capture on the GPU before reading it back, and convert its colours with NEON on AArch64 without starting a conversion thread for every frame.
- GPU readback now runs ahead of encoding, so waiting for the next GPU copy overlaps the current encode instead of adding the two times together. Each stage keeps only the latest frame; a slow encoder cannot build a queue of old pictures.
- Google Cast and Miracast ask for 50 ms of receiver buffering instead of 100 ms.

## v2.13.0

- Casting returns capture buffers as soon as conversion finishes, instead of holding them through encoding and sending. Scaled frames reuse their pixel lookup tables, and a congested network drops outgoing packets instead of blocking the media threads. Receiver buffering and codec quality settings are unchanged.
- Ports from PortMaster run. Their scripts quit straight back to unslot looking for PortMaster's `control.txt`, which unslot did not have. unslot now brings the parts of PortMaster a port's script uses, with gptokeyb, PortMaster's patcher and the LÖVE it runs on, the tools ports unpack their games with, bash and `zip`, the OpenAL, Vorbis and mpg123 that BaseOS has none of, and the SDL the H700 needs, and puts them, and `Ports`, where those scripts look. The handheld's buttons are mapped to SDL's controller as printed, worked out from each model's buttons and sticks. Select + Start quits a port that runs gptokeyb.
- A port that needs one of PortMaster's runtimes, such as Godot, Mono or .NET, asks before it starts whether to download it, saying how big it is, and shows the download going. There are some 2 GB of them, too many to bring in every update, so each comes from PortMaster's releases the first time a port needs it, checked against PortMaster's checksum, and goes in `System/PortMaster/libs`, which updates keep.
- A port's picture fills the screen. One that asked for a fullscreen window smaller than the screen, such as 640x480, was drawn that size in a corner; SDL now keeps the size it asked for and scales it to the screen, sharp bilinear, keeping its shape.
- The volume keys work in ports, at unslot's own level, which they move as they do in unslot. A port plays through ALSA, which unslot cannot scale, so while one runs the level goes on the codec's volume, which is put back when it ends.
- A port that exits quickly cannot leave its volume handler running behind unslot. The handler now owns the port process and restores the mixer before unslot starts again, including when the port cannot start.

## v2.12.0

- Frame Blending, on each system's Screen settings and the Screen page in the menu over a game: Mix averages each frame with the last, as flickering transparency was drawn for, and Ghosting fades like the Game Boy, Game Boy Color or Game Boy Advance LCD. It is done on the GPU, so it works under every core.
- Saturation and Contrast, under General and on the in-game Screen page, nine steps each.
- Six more steps of brightness below the backlight's lowest: the brightness keys keep going down by dimming the picture, and up undoes them first.
- Left Stick as D-Pad, under Gameplay on handhelds with a left stick, on by default: the stick presses the D-pad past half tilt, so D-pad games play with it. The D-pad wins while both are held.
- Fast Forward has 1.5× and an Off, and its default is 6×.
- Battery Display, under General: the icon and percentage, the icon, or the percentage.
- A game that takes unslot down while it loads is not started again at the next boot. unslot opens on the shelf, and the resume state it went down on is moved aside, so the game starts clean from its save.
- Saves RetroArch wrote compressed are read, instead of the game starting blank and writing over them. A save that is there but cannot be read is never written over.
- Gambatte boots the Game Boy BIOS on the card, when there is one.
- Kinder to the SD card: temporary files a crash left behind are cleared at start, and before a power off or restart the card is synced, the Wi-Fi driver let go of, waiting at most five seconds, and synced again, with nothing left writing to the log.
- The speaker stays quiet until there is sound, and is shut before a power off or restart, so neither ends on a pop.
- From slot upstream: mGBA's fixes for MBC2 saves, flash saves past a bank switch, centred Game Boy channels and the first frame after the LCD comes on.

- Nintendo DS, from `Games/NDS`, run by DraStic. unslot closes while a DS game runs, as it does for a port, and comes back when the game ends. DraStic brings its own stand-ins for the DS BIOS, so none goes in `BIOS`, and keeps its saves, states and settings in `Saves/NDS`, which updates leave alone. Its own menu, with its states and settings, is on Select + X. The Screen settings have no DS row, as DraStic draws the game.
- A tap of Menu in a DS game stops it and opens unslot's menu over its picture, with Resume and Exit Game; Exit Game has DraStic save and close. The volume keys and the mute chord work as in any other game, at the same level for the speaker and the headphones, and each press shows a bar over the game for a moment.
- DS games sit on the shelf as DS Game Cards, with the corner cut at the top right and NINTENDO DS on the strip under the label, and Game Art fetches their art.
- A card whose only game is a DS game opens on the shelf instead of starting it, as a single game of another system is, so the game does not start again each time DraStic is left.
- Jumping by letter through a shelf of thousands of games stays smooth. Each frame measured every cart between the old place and the new one; now it measures the few near the screen. The shelf glides over the last few carts of a jump instead of flying the whole letter past an empty screen.
- A letter jump no longer holds the screen until the labels it lands on are drawn; they come in as they are ready. Only the first screen at start waits for them, and for no more than five seconds.
- Ejecting a game closes its Core Options page too, and a core dying under a game closes its Controls and Core Options pages.
- Achievements work offline after switching between softcore and hardcore, and hardcore unlocks stay earned when the game is started again without a connection.
- With more than one update pack on the card, the newest version goes in, not whichever sorts last by name: `unslot-v2.9.1.pak` no longer wins over `unslot-v2.12.0.pak`.
- Update packs are checked and unpacked a piece at a time instead of whole in memory. Unpacking v2.11.0's 240 MB pack took about 460 MB of the handheld's 1 GB, so a pack would have stopped going in a few releases from now. A pack can also carry new, compressed entries or new lines in its note, and this release still installs it; the note it writes is byte for byte what every unslot since v2.2.0 reads.
- `System/licenses` has rcheevos's MIT notice, which its licence requires to travel with the achievements code, and DraStic's readme and SDL's licence beside DraStic, with where each came from.

## v2.11.0

- Hardcore achievements, under Settings → Gameplay. Turning it on takes effect from the next game; turning it off counts at once. In hardcore nothing may rewind or load a state, so the States page hides Load, and, as in RetroArch, a little play is wanted between pauses, so that pausing cannot step through a game a few frames at a time. RetroAchievements now accepts hardcore unlocks from unslot, which identifies itself as a libretro frontend.
- A ROM or disc whose hash RetroAchievements does not know, often another region's release, falls back to the set of the game of the same title there, in softcore, as another release's memory may not line up for every achievement.

## v2.10.0

- Bezels for every system. Each system's Screen settings, and the Screen page in the menu over a game, have a Bezel row, with the overlays from R. Savant's Anbernic H700 Overlays pack built in at 640 by 480, 720 by 480 and 720 by 720 for the NES, SNES, Genesis and Mega Drive, Master System, Game Gear, PC Engine, Game Boy family, Neo Geo, WonderSwan and more. The game is drawn in the bezel's window, as RetroArch does, and the bezel over the whole screen. A PNG of your own in `Bezels/<system>` is listed with them; with a KNULLI or Batocera `.info` beside it the game goes where that says, else in the PNG's clear middle. Stretch shows the game without the bezel.
- Apps, in the menu: Files, Books, Manuals, Gallery and Music, and ports. Books reads text, EPUBs and PDFs and keeps your page; Gallery shows pictures; videos play with L1 and R1 skipping ten seconds; Music plays on with its page closed and holds while a game runs. Ports in `Ports`, laid out as PortMaster does, run with unslot closed and it comes back when they end.
- Upload from Phone: scan the code with a phone on the same Wi-Fi to send the card a wallpaper or a game.
- Controls: remap the buttons for every game, for a system or for one game.
- The SP's slot comes in Graphite, Platinum, Pearl Pink, Pearl Blue and Pearl Blue Dark, and slots of your own can be added to the card.
- Clear All Art on the Game Art page, after a second press, takes every label off the card.
- Auto-Update Cores fetches new builds of the cores on the card once a start has the Wi-Fi up.
- D-Pad as Stick: on a handheld without an analog stick, the D-pad moves the left stick in games.

## v2.9.1

- Nodosumi, the Dreamcast core, is now 1.1. Games that support vibration rumble, rendering is faster, which smooths out Crazy Taxi 2, and depth is fast by default; a game that shows z-fighting can turn on the new Accurate depth core option. Each release now ships Nodosumi's latest release.

## v2.9.0

- Cast to a Miracast TV as well as a Chromecast. Under Network → Cast, TVs and projectors that take Miracast over Wi-Fi Direct, such as LG, Samsung and Roku TVs and the HY300, are listed with the Chromecasts and marked Miracast. Pick one, accept the handheld on the TV if it asks, and it shows the handheld's screen at 640 by 480 and up to 60 fps, less in the heaviest games, with the sound. The sound goes as AAC to a TV that takes it, as Android-based ones need, and as LPCM to the rest. Wi-Fi Direct uses the handheld's second radio, so the home Wi-Fi stays connected while casting. The TV has to lead the Wi-Fi Direct group; a TV that wants the handheld to lead it says so and is not cast to.

## v2.8.3

- Real carts fetched from ScreenScraper are all drawn the same size. Each was fitted inside its own system's model, so a SNES cart came out big and a Genesis cart small. Every real cart now stands as wide as a GBA cart or as tall as a Game Boy cart, whichever it reaches first, and goes into the slot the same way.
- Game Art no longer fetches a picture of the physical media for arcade games, the computers, Game & Watch, PICO-8 and TIC-80. ScreenScraper has a cabinet, a machine or a whole set there, not a cart, so these keep unslot's own model with the real label. Pictures already fetched for them are no longer drawn.

## v2.8.2

- The menus fill a square screen, such as the RG CubeXX's. They were drawn in a 720 by 480 strip across the middle with black above and below. The shelf, menus and settings are now laid out at 720 by 720, with the cart slot and footer at the bottom and the shelf and lists in the middle. Games keep their shape as before. Other handhelds are unchanged.

## v2.8.1

- The Xbox Wireless Controller stays connected over Bluetooth. Pairing was asked for before bluetoothctl's agent was in, and bluez turns bonding off while no agent is registered, so the pad linked up, was never bonded and dropped straight after. Pairing now waits for the agent first.
- Bluetooth and USB controllers have their own button map, with A, B, X and Y as printed on an Xbox pad, the bumpers as L1 and R1, the analog triggers as L2 and R2, View, Menu and the Xbox button as Select, Start and Menu, and the stick clicks as L3 and R3. They used the handheld's own button codes, so most buttons were wrong. The Xbox pad's right stick is read too.
- Games that rumble, Dreamcast, N64, PlayStation and the GBA rumble carts among them, rumble a paired Xbox Wireless Controller as well as the handheld.
- Sound on TV, under General, while the picture is on a TV. Off, the sound stays on the speaker or headphones, for a screen with no speakers.

## v2.8.0

- Game Art fetches the game's real cartridge or disc. When ScreenScraper has a render of the actual cart, under physical media, the shelf draws that cart as it is in place of unslot's model. Failing that, the scan of the real label goes on the model, and only after that the box art and logo as before. Renders are kept in `Labels/<system>/Renders` next to the labels. Games that already have a label keep it; delete the label and fetch again to get the real one.
- Cast is in the menu over a game too, so a game can be put on the TV without leaving it. B on the list of TVs goes back to the menu.
- The footer shows a cast icon next to Wi-Fi and Bluetooth while the screen is being cast.

## v2.7.1

- Paired Bluetooth controllers and headphones stay paired across a restart. bluez keeps its pairings in `/var/lib/bluetooth`, which BaseOS clears at every boot, so each one had to be paired again. They are now copied to `Config/bluetooth` on the card whenever something pairs or is forgotten and when Bluetooth turns off, and put back before Bluetooth turns on.
- The PSP's UMD on the shelf looks like a UMD: the round-topped white shell with the disc showing through its window, the game's art on the disc round the white UMD hub, and the PSP logo and the controller on the strip below.

## v2.7.0

- Cast the screen to a Chromecast or a Google TV over Wi-Fi, under Network → Cast. Pick a TV from the list and it shows what the handheld does, games and menus alike, with the sound; the handheld's speaker and headphones go quiet until the cast stops. A on that TV in the list again stops it, and Y looks for TVs again. The picture keeps its shape, with black bars at the sides. It runs at up to 60 fps, and heavier games, such as Dreamcast ones, at about 35.

## v2.6.1

- Bluetooth LE controllers pair, the Xbox Wireless Controller among them. The radio was powered on before bluetoothd was running, and BaseOS's kernel only turns on LE security when bluetoothd powers it, so an LE pad linked up but never paired. Turning Bluetooth on now hands the power to bluetoothd.
- A controller only shows as Connected once its buttons reach unslot, and headphones once they are paired. bluez called a device connected the moment a link came up, so a pad that was never going to work showed as Connected, on and off.
- The Devices list no longer reorders as things connect and drop, so A acts on the device it is on. It refreshes every second while it is open, and reads every device in one go instead of one at a time.
- A pad that links up but never pairs is forgotten, so it stops reconnecting in a loop, and the page says so.
- Bluetooth works again after being turned off and on. Turning it off cut the chip's power, and turning it on did not load the chip's firmware again, so it stopped answering until a restart.

## v2.6.0

- Nodosumi comes with unslot and runs Dreamcast games, with Flycast as the other choice. An update replaces `System/`, so a Nodosumi copied there by hand used to be swapped back for Flycast. Saves and states made under Flycast's name stay in `States/DC/flycast`.
- HDMI out. With a cable in, unslot draws on the TV at 720p and sends the sound there; pull it out and unslot comes back on the panel. A game in play is saved and picks up where it was. Closing the lid while on the TV doesn't put the game to sleep. Ported from slotPlus.
- RetroAchievements, under Network → RetroAchievements. Sign in with your username and password. Only the token RetroAchievements sends back is kept, in `Config/retroachievements.conf`, and entering no username signs you out. Unlocks, mastery and leaderboard scores pop up at the top of the screen. It is softcore only, and the Dreamcast, N64 and PSP cores are left out because they run in their own process. The rcheevos glue comes from machomano's slot-cheevos.

## v2.5.0

- 32 more cores to download, under Network → Cores, or from a game's core list, where a core not on the card says Download. They come from unslot's own `cores` release, copied from libretro's buildbot and signed with the release key, and go in `Cores/` on the card, which updates leave alone. X on the Cores page removes one. Each loads on an RG34XXSP, and those tried with a game there ran at full speed.
- The GBA keeps its board of two cores until another GBA core is downloaded, and from then on lists its cores as other systems do.

## v2.4.0

- A core can be set for a whole system as well as for one game. START on a game opens its cores as before: A sets one for that game, and Y for every game on its system. A game given its system's core follows the system from then on. The picks are kept in `Config/system_core.txt`.
- X and Y reach the game when turbo is off, so a Dreamcast pad has all four face buttons.
- A core that falls behind no longer pitches its sound down: the sound's rate stays within 1% of the core's.

## v2.3.0

- Power, on the main menu: Restart, Shut Down, and Reload unslot, which starts unslot again without restarting the device.
- Dreamcast games are no longer autosaved, and other games are autosaved every five minutes instead of every minute. A Dreamcast autosave held the game up long enough to drop frames.
- A save state comes back from the core through shared memory and is packed with LZ4, so saving one doesn't stall the game. States saved before this still load.
- When a core crashes during a game, the cart comes back out with the alert for a game that won't open, instead of the game freezing.
- A disc set kept in its own folder, as Redump sets are, shows on the shelf as the disc named after the folder.
- File sharing and Syncthing keep running when unslot restarts, so a transfer isn't cut off.
- Wi-Fi gets an address on a flashed card image: the script that starts DHCP was not executable there.

## v2.2.1

- Game Art passes over a game ScreenScraper turns away with a 403 or another error, instead of stopping the whole run, and says on the Game Art page how many it skipped. The game still gets its turn at libretro.
- The boot logo is drawn the moment the panel is unslot's, so a restart is not black while the shelf is built.
- Dreamcast games show an FPS counter.
- A GPU core's frames are handed to the frontend in step, and its sound is held to its rate, rather than run dry or fill and wander.
- Syncthing, under Network → Services. Its web page is at `http://<device>:8384`, signed in to as root, and X shows the device ID as a code for the Syncthing app to scan. Folders added there go on the card.
- Games Syncthing brings go on the shelves as they land, new systems too, and the top of the shelf says how far it has got, how much is left and about how long it will take.
- File sharing starts: the Samba it uses needed a library BaseOS does not have, which now comes with it.
- A flashed card image keeps unslot's space on ext4, which a reset mid-write cannot corrupt, and grows it in place on first boot. Windows and macOS cannot open it: add games over File sharing or Syncthing. Updates and slot cards stay on FAT.

## v2.2.0

- Forty-two more systems, fifty-five in all: arcade (FinalBurn Neo and MAME 2003-Plus, with CPS-1, CPS-2, CPS-3 and Neo Geo on shelves of their own), Neo Geo CD, Famicom Disk System, Nintendo 64, Virtual Boy, Pokémon mini, Game & Watch, 32X, Sega CD, SG-1000, Dreamcast, PC Engine CD, SuperGrafx, PC-FX, the Atari 2600, 5200, 7800, 800 and ST, ColecoVision, Intellivision, Vectrex, Odyssey², Channel F, Supervision, Mega Duck, MSX, Commodore 64, Amiga, ZX Spectrum, Amstrad CPC, DOS, PC-98, X68000, ScummVM, PICO-8, TIC-80 and the PSP, each on its own media.
- Nintendo 64, Dreamcast and PSP draw on the GPU: their cores are built for the Mali's OpenGL ES and get a context of their own.
- Arcade sets show the game's name, not the zip's, and a board's BIOS zip stays off the shelf.
- START on a game whose system has more than one core picks the core from a list.
- X on the shelf searches every system's games by name. The results show each game's media with its label, and A turns to its shelf with it in the slot.
- The Ko-fi link is gone: FinalBurn Neo's licence does not allow asking for donations.
- Updates come as `unslot-<version>.pak`: the release's MinUI.zip, untouched, with its version and checksum signed by unslot's release key. unslot installs a pack from the Updates page or the card's root only when it checks out, and leaves any other as `.bad`.

## v2.1.0

The first unslot, forked from slot 1.7.0.

- Ten more systems: NES, SNES, Genesis, Master System, Game Gear, PC Engine, Neo Geo Pocket, WonderSwan, Lynx and PlayStation, each on its own shelf as its own media.
- Wi-Fi with an on-screen keyboard; Bluetooth controllers and headphones.
- Analog sticks on the models that have them.
- Services: SSH, card sharing over SMB, Tailscale and WireGuard.
- Updates over the air for unslot and BaseOS. A release's `MinUI.zip` also turns a slot card into an unslot one.
- Game Art: labels found online, by CRC and file name. It keeps going while you play, and each label shows on the shelf as soon as it is found.
- Twelve bundled wallpapers, and JPG wallpapers of your own.
- Wi-Fi and Bluetooth in the shelf footer, and the unslot name and logo throughout.
- Moulded plastic grain and softer light on the new systems' carts, cards and discs.
- Every page's buttons are shown with their icons and say what they will do for the row you are on.
- Menu sounds recorded from real buttons and switches, and haptics for a cart going home, a setting changed or something refused. Each can be turned off in Settings → General.

## slot

## [1.7.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.7.0)

- The slot, carts and shelf now have a skeuomorphic effect, with light and dark themes and bundled wallpapers. Huge thanks to Markus for this amazing work! (#74, @MarkusMaribu)
- An in-game menu: tap MENU to pause the game behind it. A double tap still goes straight to States.
- Favorites: Y stars a cart onto its own shelf. (#89, @diluno)
- A Recents shelf of the last 10 games, switched on from Settings -> General.
- slot remembers the shelf and cart at power off and boots back onto them. (#53)
- Per-platform bezels. Markus again! (#77, @MarkusMaribu)
- On 4:3 panels the shelf fills the screen. (#81, @diluno)
- Game Titles on the General page fades the shelf name into the selected game's name. (#84)
- A 1 frame run-ahead setting for GBA games on mGBA. (#56, @454135431515)
- Wallpaper Tint darkens your own wallpaper on the shelf.
- GBA, GB and GBC each get their own Shader and Color Correction rows. (#83, @paulocoe-creator)
- LCD3x is offered for GB and GBC games. (#88, @paulocoe-creator)
- Game Boy stretch now properly only widens the picture.
- The backlight steps follow a curve, so the low-end goes dimmer. (#54, @flo333)
- Holding a direction repeats it in menus, the clock and the shelf letter jump, but never in play.
- RG34XX uses its own chords for brightness and the menu display. (#85, @paulocoe-creator)
- The RG28XX picture is turned the way BaseOS says.
- Restart no longer hangs on a black screen: the WiFi driver is unloaded first.
- Muted play keeps its frame rate. (#51, @flo333)
- Fast-forward no longer stutters on frames that take longer than average. (#70)
- gpSP no longer crashes when a crowded boot left its JIT cache unmapped.
- Core options follow the platform that is playing. (#82)
- Card logs moved into a `Logs` folder, and the session log rotates. Card alarms are logged too.

## [1.6.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.6.0)

- Runs on the RG28XX: its panel is mounted portrait, so slot turns the picture onto it. (#35, @GamerAnim)
- Pokémon Pinball: Ruby & Sapphire rumble. mGBA now sees the game's Game Boy Player check. You still need to turn rumble on in game settings. (#25)
- A red alarm shows when the SD card turns read-only or a save fails to write.
- A new shortcut for mute: SELECT + VOL+ / VOL-. The 34XX has a fake volume wheel so VOL+ + VOL- isn't possible. (#39)
- Game Boy cartridge clocks are kept in the .sav. (#22)
- The GBA cartridge clock keeps running on gpSP while the game is off.
- Large libraries now should boot faster, and the first frame shows sooner.
- Games start faster: resting on a cart reads its ROM ahead, so big ROMs no longer wait on the SD card when you insert them.
- Wallpapers are dealt from a shuffled deck, so none repeats until all have shown.
- PNG art is turned the way its EXIF orientation tag says.
- When slot crashes it logs where, and keeps that run's log in `crash/` to attach to a bug report.
- The BaseOS startup sound no longer leaves slot silent. (#20)
- A user defined `Config/bootlogo.bmp` will take precedence over the shipped one. (#30)
- Cart shell, core and video mode files are now `.txt` instead of `.ini`, so Chrome on Windows opens them. slot renames them on first boot. (#15)
- The grid shader's lines stay even on the RG34XX and at fractional scales, and the dot shader no longer darkens a white screen as much. (#26, #36)

## [1.5.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.5.0)

- Rumble regression fixed.
- The boot logo is built to the size of the one BaseOS installed, so it fits every panel instead of only 720x480.
- Runs on the RG35XXSP: the picture fills the 4:3 screen's width and a GBA SP bezel sits underneath while a game plays.
- Screen shaders chosen per platform: Off, LCD3x, Grid or Dot for GBA, and Off, Grid or Simpletex for Game Boy and Game Boy Color.
- SELECT + B / A in game steps back and forth through the screen shaders. A game's own soft reset that holds SELECT with A or B no longer reaches it; hold A on the carousel to start a game fresh instead.
- New settings: auto save on eject, turbo buttons and rewind can each be switched off.
- Settings are grouped into Screen and Gameplay pages, and every value wraps from the last choice to the first.
- Label art is cached on the card, so the shelf no longer stutters building cart faces. New labels are cached once at boot behind a Caching New Labels screen.
- Named palettes for Game Boy games: turn on GB Palettes in the Screen settings, then SELECT + L2 / R2 in game steps back and forth through mGBA's 48 palettes.
- The speaker no longer buzzes while nothing is playing. slot lets go of the audio device after 3 seconds of silence and takes it back when sound starts. Thanks to flo333 for finding it.

## [1.4.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.4.0)

- The volume bar shows a headphones icon while they are plugged in.
- Speaker and headphones keep their own volume and mute, and switch the moment you plug / unplug.
- Settings moved from `System/` to a new `Config/` folder, so replacing `System/` on update no longer resets them. slot moves them on first boot.
- The quick menu and power menu wrap from the last item to the first, and back.

## [1.3.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.3.0)

- The SP boots to a slot logo instead of BaseOS's. slot installs `System/bootlogo.bmp` on first run and keeps the original as `bootlogo.baseos.bmp`.

## [1.2.2](https://github.com/BrandonKowalski/slot/releases/tag/v1.2.2)

- Fix for hitch in games caused by autosave. The autosave now writes to the card in the background.

## [1.2.1](https://github.com/BrandonKowalski/slot/releases/tag/v1.2.1)

- Shell colors from Cart Studio now apply to games with accented names.
- Clear GBA carts no longer show their circuit board above the label.

## [1.2.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.2.0)

- Hold X for turbo A and Y for turbo B.
- Carts on the shelf are larger, and shrink into the slot as they go in.
- Carts are drawn at their real proportions, so full label scans fit without cropping.
- Jumping a letter with Up or Down shows the letter in the slot.
- Saves now stick for games whose save is smaller than the core first reports, such as Golden Sun on mGBA.
- The seated cart no longer shows through the slot as a game starts.
- SELECT reaches the game as soon as it can no longer be the start of a shortcut.

## [1.1.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.1.0)

- Fast-forward runs several game frames per refresh, so it is properly fast, and rewind no longer records while fast forwarding.
- The About label credits BaseOS.

## [1.0.0](https://github.com/BrandonKowalski/slot/releases/tag/v1.0.0)

- Game Boy and Game Boy Color, each on its own shelf. L1 and R1 switch shelves, and carts are drawn at their own size in their own plastics.
- Two cores, mGBA and gpSP. Press START on a cart to open it and swap the chip.
- Link play between two RG SPs over WiFi: the link cable and the Wireless Adapter for Pokémon trades and Advance Wars, mGBA's link mode for Mario Kart, and Game Boy link for Tetris.
- A quick menu on the shelf for fast forward speed and sound, rumble, color correction, the date and time, and About.
- Game Boy games stretch to fill the screen with L1 and go back with R1.
- The real BIOS boot animation plays when the card has one.
- Per-cart shell colors, set in `cart_shell.ini`.
- Up and Down jump through the shelf a letter at a time.
- Your own folder layout on the card is kept, and slot runs on upstream BaseOS.

## [0.1.1](https://github.com/BrandonKowalski/slot/releases/tag/v0.1.1)

- The game holds still behind the power menu.
- Rewind records at every speed and replays exactly what happened.

## [0.1.0](https://github.com/BrandonKowalski/slot/releases/tag/v0.1.0)

- First release: a GBA-only shelf of cartridges with an insert scrape and clunk.
- The game in the slot resumes on the next boot. Closing the lid sleeps and saves.
- Save states with a switcher, rewind, fast-forward, brightness, blue light and volume.
- A power menu on a held POWER, and an About label.
