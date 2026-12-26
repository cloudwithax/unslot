<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/unslot-dark.svg">
  <img src="assets/brand/unslot-light.svg" width="420" height="200" alt="unslot.">
</picture>

**The only fully featured skeuomorphic frontend for [BaseOS](https://github.com/cloudwithax/BaseOS), tailored to your RG XX series handheld.**



<a href="LICENSE"><img src="https://img.shields.io/github/license/cloudwithax/unslot?style=for-the-badge&labelColor=242429&color=4d4d57" height="32" alt="License"></a>
<a href="https://github.com/cloudwithax/unslot/releases"><img src="https://img.shields.io/github/v/release/cloudwithax/unslot?style=for-the-badge&labelColor=242429&color=e8473f" height="32" alt="Release"></a>
<a href="https://github.com/cloudwithax/unslot/releases/latest"><img src="https://img.shields.io/github/v/release/cloudwithax/unslot?style=for-the-badge&label=Download&labelColor=242429&color=e8473f" height="32" alt="Download latest release"></a>
<a href="https://unslot.clxud.dev/docs"><img src="https://img.shields.io/badge/Docs-open-e8473f?style=for-the-badge&labelColor=242429" height="32" alt="Read the documentation"></a>

</div>


<p align="center">
<img src=".github/resources/screenshots/unslot/shelf-pc-engine.png" width="49%" alt="PC Engine HuCards on the shelf over a pixel-art city">
<img src=".github/resources/screenshots/unslot/shelf-playstation.png" width="49%" alt="A PlayStation disc on the shelf, its system named above the slot">
</p>


## What it does

- **Fifty-six systems**, from arcade boards to the PSP, each on its own shelf as the media it came on: carts, cards, discs, floppies and tapes. Nintendo 64, Dreamcast and PSP draw on the GPU. The DS runs in DraStic, with unslot's menu on Menu and DraStic's on Select + X. PICO-8 carts play in fake-08, or in your own PICO-8, with Splore on the shelf and its favourites put beside it.
- **Wi-Fi** with an on-screen keyboard, and **Bluetooth** controllers and headphones.
- **Analog sticks** on the models that have them.
- **Services:** SSH and SFTP, sharing the card over SMB, Syncthing (add the device by scanning its ID), Tailscale (sign in by scanning a code) and WireGuard.
- **Updates over the air**, for unslot and for BaseOS under it, with an automatic rollback if a new version never starts, release notes under **What's New** before installing, and a one-time summary the first time a new version boots.
- **Game Art** finds a label for each game online, matched by CRC and file name. It keeps going while you play, and each label shows on the shelf as soon as it is found.
- **Game info:** press B on the shelf to open the game's Info: its year, genre, developer, publisher, players, your playtime and its synopsis, in your `region=` language when ScreenScraper has it. Game Art keeps it beside each label it finds from ScreenScraper, and Find Missing Art fills it in for games that already have a label, leaving the label alone. Left and Right turn the pages.
- **RomM:** sign in to your own [RomM](https://github.com/rommapp/romm) server by scanning a code, fetch its games onto the shelf or send them from RomM's web page, keep saves in step with RomM (and with Grout handhelds), and take each game's art from RomM in place of Game Art's.
- **Playtime & RetroShelf:** tracks active playtime for every game across all systems in `Config/playtime.json`, shows a game's total time on the shelf and a ranked **Playtime** breakdown in the menu (with sort by Most played, Recent or A-Z and A to jump to any game), and optionally links to [RetroShelf](https://www.retroshelf.org) via QR code under Settings → Online → RetroShelf to sync play sessions automatically when online.
- **Menu sounds and haptics:** recorded clicks of real buttons and switches, and a nudge of the rumble motor when a cart goes home or a setting changes. Both can be turned off in Settings → General.
- **Search:** X on the shelf finds a game by name on every system's shelf, with each result's cart, card or disc beside it, and A takes the slot to it.
- **Random game:** X on the Search results, or Done on an empty search, takes the slot to a game picked from every visible system's shelf, never the one it picked last.
- **Hide a game:** hold B on the shelf for a moment to take the highlighted game off every shelf, Recents, Favorites and Search, for a stray BIOS file or the second disc of a set. The list is `Config/hidden.txt`, one path from the root of the card per line (`Games/PSX/Game (Disc 2).cue`; `#` starts a note), so it can be edited by hand. Settings → General → **Show Hidden Games** puts them back on the shelves, and holding B on one then brings it back for good. Game Art, RomM and scraping still see hidden games.
- **RetroAchievements**, softcore or hardcore, and they keep working offline once a game's set is cached.
- **Bezels** for every system, with R. Savant's H700 overlay pack built in, and **custom shaders** from RetroArch `.glsl` files.
- **Stick LEDs:** full RGB thumbstick ring controls under Settings → General for Anbernic H700 (RG CubeXX, RG40XX H/V) and TrimUI A133P handhelds, with Rainbow, Cycle, Solid, Breath, Pulse, directional-wave Reactive, and Custom Cycle modes, plus a live visual HSV **Color Picker** and 2–8 stop **Sequence Editor**.
- **Apps:** Files, Books, Manuals, Gallery and Music (with cached tag indexing, Likes, Playlists including `.m3u`/`.m3u8`, Shuffle/Repeat, Queue, Search and Last.fm-style listening Stats) on their own shelf, and PortMaster-style ports in `Ports` on theirs, as discs.
- **Browser:** a web browser made for the handheld, on the Apps shelf (H700 only). The address bar stays on screen, the D-pad or stick moves the pointer to it or around the page, and the keyboard docks under the page. Bookmarks and recent pages are on its start page. The engine is [Servo](https://servo.org), by way of [RetSurf](https://github.com/mxmgorin/retsurf). Its source is at [cloudwithax/unslot-browser](https://github.com/cloudwithax/unslot-browser).
- **Cast to a TV** over Wi-Fi, to a Chromecast or Google TV, or to a Miracast TV over Wi-Fi Direct.
- **Controls:** remap the game's buttons for every game, for one system or for one game, and use the D-pad as the left stick on handhelds without one.
- **Upload from Phone:** scan a code to send the card any file or folder, a wallpaper or a bezel from a phone or computer on the same Wi-Fi. Sort for Me puts games on their shelves and music, books, pictures and videos where their apps read; or pick any folder on the card.
- **Take it with you:** the same page goes the other way too. One tap downloads a zip of Saves, States and Config (streamed, so a big States folder is fine), the screenshots on the card are listed newest first to save, and Download logs gives a zip of Logs with your version and handheld, minus anything that looks like a login or key. The backup leaves out sign-ins, Wi-Fi passwords, VPN and Syncthing keys and the kiosk lock, so you sign in again after restoring. Like sending, the page is open to anyone on the Wi-Fi who has the page, and only while Upload from Phone is open.
- **Wallpapers:** a bundled set, or any PNG or JPG of your own.

Everything slot does is still here: the carts, the shelves, the link cable, the in-game menu and the save handling.

## Apps, artwork and screen effects

The **Apps** shelf contains Files, Books, Manuals, Gallery, Music and, on H700 handhelds, Browser, and the **Ports** shelf the
ports in `Ports`, each a disc with its label from `Labels/PORTS`. Each opens directly from its cart and returns to the shelf with B. Books reads text, EPUBs and PDFs and
keeps your page; Gallery shows the pictures in `Pictures`, and videos play there with L1 and R1
skipping ten seconds; Music indexes large libraries with cached tags, Likes, custom and `.m3u`/`.m3u8` Playlists, Shuffle/Repeat, live queueing, Search and Last.fm-style Stats, plays on with its page closed, and holds while a game runs. PDF reading
and video playback use the bundled `System/bin/mutool` and `System/bin/ffmpeg`.

Browser runs with unslot closed, as a port does. The D-pad or left stick moves the
pointer and A clicks, on the page and on the bar above it: back, forward, the address, reload, the
star that bookmarks the page, tabs and the menu. The right stick scrolls, L2 and R2 go a screen up
or down, L1 and R1 change tabs, B goes back, X takes an address from anywhere and Y reloads, or on
the start page removes the bookmark under the pointer. Start or Menu has the rest, Quit among them.
Sites are asked for their mobile pages, which are lighter; Settings has the desktop ones. Downloads
go in `Downloads`.
Bookmarks, history and sign-ins are in `Config/browser`, which the phone page's backup leaves out.

Ports run with unslot closed, which comes back when they end. Ports from
[PortMaster](https://portmaster.games) run as they are: put the port's `.sh` and its folder in
`Ports`, as PortMaster lays them out, with any game files the port asks for. unslot brings the
parts of PortMaster their scripts use, with bash, Python 3, `zip`/`unzip`, `patch`, `jq`, `file`,
`zstd`, `make`, gptokeyb, LÖVE, PortMaster's patcher, the SDL the H700 needs, and the standard
Ubuntu 22.04 (plus OpenSSL 1.1) shared libraries for both 64-bit `aarch64` and 32-bit `armhf`
ports; it maps the handheld's buttons as printed, scales a port's picture to fill the screen, and
keeps the volume keys working. Select + Start quits a port that takes gptokeyb's keys. A port that
needs one of PortMaster's runtimes, such as Godot or Mono, asks before it starts whether to
download it from PortMaster, over Wi-Fi; runtimes are kept in `System/PortMaster/libs`, through
updates. A port that needs an uncommon library unslot does not bring and BaseOS has not got may
still not start; `Logs/ports.log` says why.

**Settings → Online** holds Upload from Phone, Game Art, RomM, Art While Asleep, RetroAchievements,
Trophy Room, RetroShelf, Updates, Cores and **Auto-Update Cores**, which fetches new builds of the cores on the card once a
start has the Wi-Fi up. Game Art's **Clear All Art** takes every label off the card, on a second
press. Settings → Network keeps Wi-Fi, Bluetooth, Cast and services.

Turn on **Art While Asleep** to find missing labels during standby with Wi-Fi connected. The
search postpones shutdown while charging or above 20% battery. The selected
Power Off After timeout starts again after scraping finishes.

**Show FPS**, under Settings → Gameplay, puts the frames a second the core is running at in the
game's top left corner, beside the rate it aims for, such as `59.9 / 60`, updated about twice a
second. Fast forward shows the real, higher rate. It is drawn over the game, so a screenshot or a
cast shows it too.

**Settings → Online → BIOS** lists, for each system whose games are on the card, the BIOS files it
uses: Present, Wrong file (empty, or a GBA BIOS that is not the real one), Missing, or Optional for
a file the core plays without. A name followed by `+3` is one of four that would do. The page
reads the card each time it opens and does not check a file's contents beyond that.

**Settings → Power:** **Sleep After** is Off by default, or 1, 3, 5 or 10 minutes
without input, on the shelf, in menus or in games. Sleeping saves the game and leaves its
cart seated. Buttons, sticks, controllers, volume keys and the lid restart the timer.
Link sessions, Gallery videos, playing music, casting and downloads keep it awake.
**Power Off After** sets how long standby lasts: 1, 3 (default), 5, 10 or 30 minutes,
or Never. Link and Art While Asleep retain their standby exceptions.

**Settings → Network → Hostname** names the handheld on the network. Use 1–63 ASCII
letters, digits or hyphens, with no hyphen at either end. The name is saved in
TF1's `baseos.conf`, even if unslot runs from TF2; restart to use it. It does not
rename the running handheld.

**Settings → General → Boot Logo** (on BaseOS H700 handhelds; hidden on TrimUI A133P), chooses unslot, BaseOS's original,
or a picture in `Bootlogos/`. PNG, JPEG and 24-bit BMP pictures are fitted to the panel
without stretching or enlarging, and installed in the background. Upload from Phone
also accepts a **Boot logo**, up to 8 MiB, and selects it when it arrives.

**Settings → General → Stick LED** (on handhelds with RGB stick rings: RG CubeXX, RG40XX H/V, and TrimUI A133P) picks between Off, Rainbow, Cycle, Solid, Breath, Pulse, Reactive (smooth directional waves following each thumbstick), and Custom Cycle. Under Solid/Breath/Pulse/Reactive, **Stick LED Color** cycles presets with Left/Right or opens a visual HSV **Color Picker** on A with live ring preview. Under Custom Cycle, **Stick LED Sequence** opens a 2–8 stop sequence editor to add, edit, reorder and remove colors.

**Controls:** remap which of the handheld's buttons presses each of the game's sixteen, under
Settings → Gameplay → Controls. Maps live in `Config/Remaps`, which an update leaves alone, as
`All.txt` for every game, `<SYSTEM>.txt` for a system and `<SYSTEM>/<game>.txt` for one game.
**D-Pad as Stick**, beside it, moves the left stick with the D-pad on a handheld that has no
analog stick.

**Cast to a TV**, under Settings → Network → Cast, or from the menu over a game. Chromecasts and
Google TVs are listed with TVs and projectors that take Miracast over Wi-Fi Direct, marked
Miracast. Google Cast sends a 16:9 picture up to 480 lines high; Miracast sends 640 by 480. Both
aim for 60 fps, less in the heaviest games, keeping the handheld picture's shape. Capture is
scaled on the GPU before encoding; the next readback overlaps the current encode without a
growing frame queue. Both protocols request 50 ms of receiver buffering.
Miracast sends AAC to a TV that takes it and LPCM to the rest; Google Cast uses Opus.
Wi-Fi Direct uses `wlan1` alongside the home Wi-Fi on `wlan0`, on the same physical radio.
The search keeps listening for Google Cast throughout the Wi-Fi Direct scan and collects split
service replies, rather than needing every record in one packet. A TV that insists on the
handheld leading the Wi-Fi Direct group is not cast to. The footer shows a cast icon while the
screen is on a TV, and **Sound on TV** under Settings → General decides whether sound follows it.

**The SP's slot** comes in Graphite, Platinum, Pearl Pink, Pearl Blue and Pearl Blue Dark, and
slots of your own can be added to the card.

**Custom shaders:** put single-pass RetroArch `.glsl` files in `Shaders/`, or a `.glslp` preset
with `shaders = 1`, its `shader0` file and optional `filter_linear0 = true`. Choose the file after
the built-in effects under Settings → Screen → the system → Shader, or the in-game Screen page.
Shader parameters use their declared defaults. Multi-pass presets and Slang shaders are not supported.
If a shader cannot compile, the built-in effect remains available and `Logs/slot.log` records why.

**Bezels:** each system's Screen settings, and the Screen page in the menu over a game, have a
Bezel row. R. Savant's Anbernic H700 Overlays pack is built in at 640 by 480, 720 by 480 and 720 by
720 for the NES, SNES, Genesis and Mega Drive, Master System, Game Gear, PC Engine, the Game Boy
family, Neo Geo, WonderSwan and more. The game is drawn in the bezel's window, as RetroArch does,
with the bezel over the whole screen; Stretch shows the game without it.

**Custom bezels:** place PNGs and optional `.info` files in `Bezels/<system>/`. With a KNULLI or
Batocera `.info` beside it the game goes where that says, else in the PNG's clear middle. A
RetroArch `.cfg`
can name its picture with `overlay0_overlay`; a custom viewport is used when present. This imports
the artwork, not touch controls or multiple overlay layers. Settings → Online → Upload from Phone
accepts bezels as well as games and wallpapers; send the PNG and any accompanying `.info` or `.cfg`.

**Achievements:** sign in under Settings → Online → RetroAchievements. Play is softcore unless you
turn on **Hardcore Achievements** under Settings → Gameplay; turning it on takes effect from the
next game, and turning it off counts at once. In hardcore nothing may rewind or load a state, so
the States page hides Load, and, as in RetroArch, a little play is wanted between pauses, so that
pausing cannot step through a game a few frames at a time.

A ROM or disc whose hash RetroAchievements does not know, often another region's release, falls back
to the set of the game of the same title there, in softcore, as another release's memory may not
line up for every achievement.

**Cheats:** put a game's RetroArch `.cht` file in `Cheats/<Folder>/`, named as the game is (`Cheats/SNES/Chrono Trigger (USA).cht`; a file that differs only in its tags, such as the region, is taken too). Open **Cheats** directly from the top-level in-game Menu to toggle each cheat on and off (press **X** to turn all active cheats off at once); if no cheat file is present yet, the page shows the exact path for that game. Active cheats are kept in `Config/Cheats` and restored the next time the game starts. unslot gives the core each cheat's code, so a cheat works as the core reads codes (Game Genie, Action Replay, GameShark and the like); a RetroArch memory cheat, which has an address and no code, is skipped. In hardcore achievements there are no cheats; in softcore they are allowed, as in RetroArch. Sort for Me puts a `.cht` in `Cheats`, keeping the folders it was sent in.

**ROM patches:** put an `.ips`, `.bps` or `.ups` file beside a cartridge ROM in `Games/<Folder>/` with the same name as the game, and unslot applies it in memory as the game loads without modifying the ROM. BPS and UPS checksums are verified before starting. Saves and states stay under the ROM's own name.

**Save backups:** before a libretro game starts, unslot copies its existing battery save into `Saves/<Folder>/.backups/`, keeping the five newest distinct copies. Choose **Save Backups** in the in-game menu to restore an older copy and restart the game with it.

**Time zone:** on BaseOS 1.5 and later, Settings → General → **Time Zone** picks your region and city and updates the handheld's clock immediately without a restart.

**Offline achievements:** launch a game online once to cache its achievement definitions. Supported
cores can then earn achievements offline, including after a restart. Unsent awards remain in
`Config/retroachievements/` until the service confirms them; reconnecting retries them. Keep that
folder with your saves. Passwords are not saved. Games whose definitions have never been cached
still need an initial connection.

## Install

unslot runs on BaseOS, so it needs BaseOS on the card in TF1 first.

**New card.** Flash the release's `unslot-<version>-<model>.img.zip` for your model to TF1: it is BaseOS with unslot already on it. Boot it once and it grows to fill the card. Its unslot space is ext4, which a reset mid-write cannot corrupt but Windows and macOS cannot open, so add games over File sharing or Syncthing. Or flash your model's BaseOS image yourself, boot it once, and copy the contents of a release's `unslot-<version>` folder onto its `BASEOS` volume (or onto a card in TF2), add games and restart.

**Already running unslot?** Settings → Online → Updates downloads the new release's `unslot-<version>.pak` and installs it when you restart. From 2.21.1 or earlier, do not restart: once it has downloaded, choose Settings → Power → **Reload unslot**, or a BaseOS update that cannot open ext4 cards may install first. Or copy the `.pak` to the root of the card yourself and restart with the power connected. `System/` is replaced, and your games, saves, labels and settings stay.

**BaseOS updates** come from unslot's own build of it, [cloudwithax/BaseOS](https://github.com/cloudwithax/BaseOS), which opens the ext4 cards unslot's images make; the original's 1.7.1 and later do not. unslot fetches a newer one by itself and BaseOS installs it at the next start. Any other `.bosupd` at the root of the card is renamed `.bad`.

A `.pak` is the release's `MinUI.zip`, untouched, with its version and checksum signed by unslot's release key. unslot installs one only if the signature, version and zip all check out. Anything else is renamed `.bad`, logged in `Logs/update.log`, and never installed. The one exception is a pack downloaded from a custom update server you chose.

**Custom update servers:** to try builds in development, open Settings → Online → Updates → **Update Server** and enter `owner/repo` for GitHub, or an `https://` link to a public repository on GitHub, GitLab, Gitea or Forgejo. Its newest release, pre-releases included, must have `unslot-<version>.pak` (`unslot-<version>-a133p.pak` for TrimUI's A133P), with a `SHA256SUMS` file beside it anywhere but GitHub, or it is turned away. unslot cannot vouch for these builds, so only use a server you trust. Only unslot's updates move: BaseOS still comes from its own releases.

**Going back to official:** the same row restores official updates and offers the latest release in place of the custom build, even if its version is lower. This could break: an older release may not read what a newer build saved, so back up the card first. If the custom build does not get as far as the Updates page, copy the official `.pak` to the root of the card and restart.

**Already running slot?** Copy the release's `MinUI.zip` to the root of the card and restart with the power connected. BaseOS installs it before the frontend starts.

> [!IMPORTANT]
> Unzip your ROMs, except for the systems whose games are zips: arcade, Neo Geo and CPS sets as the cores name them (FinalBurn Neo's sets, or MAME 2003-Plus's), and DOS and Amiga games packed that way.

## Systems

| System | Folder | Files | Core | BIOS |
|---|---|---|---|---|
| Game Boy Advance | `GBA` | `.gba` | mGBA, gpSP | `gba_bios.bin` (optional) |
| Game Boy | `GB` | `.gb`, `.gbc` | mGBA | |
| Game Boy Color | `GBC` | `.gb`, `.gbc` | mGBA | |
| Nintendo Entertainment System | `NES` | `.nes`, `.unf`, `.unif` | FCEUmm | |
| Super Nintendo | `SNES` | `.sfc`, `.smc` | Snes9x | |
| Sega Genesis / Mega Drive | `MD` | `.md`, `.gen`, `.bin`, `.smd` | Genesis Plus GX | |
| Sega Master System | `SMS` | `.sms` | Genesis Plus GX | |
| Sega Game Gear | `GG` | `.gg` | Genesis Plus GX | |
| PC Engine / TurboGrafx-16 | `PCE` | `.pce` | Beetle PCE Fast | |
| Neo Geo Pocket (Color) | `NGP` | `.ngp`, `.ngc` | RACE | |
| WonderSwan (Color) | `WS` | `.ws`, `.wsc` | Beetle Cygne | |
| Atari Lynx | `LYNX` | `.lnx` | Handy | `lynxboot.img` (required) |
| PlayStation | `PS` | `.cue`, `.chd`, `.pbp`, `.m3u` | PCSX ReARMed | `scph5501.bin` etc. (optional) |
| Arcade | `ARCADE` | `.zip`, `.7z` | FinalBurn Neo, MAME 2003-Plus | board BIOS zips beside the games, e.g. `pgm.zip` |
| Capcom CPS-1 | `CPS1` | `.zip`, `.7z` | FinalBurn Neo, MAME 2003-Plus |  |
| Capcom CPS-2 | `CPS2` | `.zip`, `.7z` | FinalBurn Neo, MAME 2003-Plus |  |
| Capcom CPS-3 | `CPS3` | `.zip`, `.7z` | FinalBurn Neo |  |
| Neo Geo | `NEOGEO` | `.zip`, `.7z` | FinalBurn Neo, MAME 2003-Plus | `neogeo.zip` beside the games or in `BIOS/fbneo` (required) |
| Neo Geo CD | `NEOCD` | `.cue`, `.chd` | NeoCD | in `BIOS/neocd`: one of `neocd_f.rom`, `neocd_sf.rom`, `neocd_t.rom`, `neocd_st.rom`, `neocd_z.rom`, `neocd_sz.rom`, `front-sp1.bin`, `top-sp1.bin`, `neocd.bin`, `uni-bioscd.rom`, and `ng-lo.rom` or `000-lo.lo` (required) |
| Famicom Disk System | `FDS` | `.fds` | FCEUmm | `disksys.rom` (required) |
| Nintendo 64 | `N64` | `.n64`, `.v64`, `.z64` | ParaLLEl N64 |  |
| Nintendo DS | `NDS` | `.nds` | DraStic |  |
| Virtual Boy | `VB` | `.vb`, `.vboy` | Beetle VB |  |
| Pokémon mini | `POKEMINI` | `.min` | PokeMini |  |
| Game & Watch | `GW` | `.mgw` | Game & Watch |  |
| Sega 32X | `32X` | `.32x` | PicoDrive |  |
| Sega CD / Mega-CD | `SEGACD` | `.cue`, `.chd`, `.iso`, `.m3u` | Genesis Plus GX, PicoDrive | one of `bios_CD_U.bin`, `bios_CD_E.bin`, `bios_CD_J.bin` (required) |
| SG-1000 | `SG1000` | `.sg` | Genesis Plus GX, Gearsystem |  |
| Dreamcast | `DC` | `.chd`, `.cdi`, `.gdi`, `.cue`, `.m3u` | Flycast | `dc/dc_boot.bin`, `dc/dc_flash.bin` (optional) |
| PC Engine CD | `PCECD` | `.cue`, `.ccd`, `.chd`, `.toc`, `.m3u` | Beetle PCE Fast | `syscard3.pce` (required) |
| SuperGrafx | `SGFX` | `.sgx`, `.pce` | Beetle SuperGrafx |  |
| PC-FX | `PCFX` | `.cue`, `.ccd`, `.toc`, `.chd` | Beetle PC-FX | `pcfx.rom` (required) |
| Atari 2600 | `A2600` | `.a26`, `.bin` | Stella 2014 |  |
| Atari 5200 | `A5200` | `.a52`, `.bin` | a5200 | `5200.rom` (required) |
| Atari 7800 | `A7800` | `.a78`, `.bin` | ProSystem | `7800 BIOS (U).rom` (optional) |
| Atari 800 / XL / XE | `A800` | `.atr`, `.xex`, `.xfd`, `.cas`, `.bin`, `.car` | Atari800 | `ATARIXL.ROM`, `ATARIBAS.ROM` (optional) |
| Atari ST | `ATARIST` | `.st`, `.msa`, `.stx`, `.dim`, `.ipf` | Hatari B | `tos.img` (optional; EmuTOS is built in) |
| ColecoVision | `COLECO` | `.col`, `.cv`, `.bin`, `.rom` | Gearcoleco | `colecovision.rom` (required) |
| Intellivision | `INTV` | `.int`, `.bin`, `.rom` | FreeIntv | `exec.bin` and `grom.bin` (required) |
| Vectrex | `VECTREX` | `.vec`, `.bin` | vecx |  |
| Odyssey² / Videopac | `ODYSSEY` | `.bin` | O2EM | `o2rom.bin` (required) |
| Channel F | `CHANNELF` | `.bin`, `.chf` | FreeChaF | `sl31254.bin`, and `sl31253.bin` or `sl90025.bin` (required) |
| Watara Supervision | `SUPERVISION` | `.sv`, `.bin` | Potator |  |
| Mega Duck | `MEGADUCK` | `.bin`, `.duck` | SameDuck |  |
| MSX / MSX2 | `MSX` | `.rom`, `.mx1`, `.mx2`, `.dsk`, `.cas` | fMSX, blueMSX | `MSX.ROM`, `MSX2.ROM`, `MSX2EXT.ROM` (required by fMSX); blueMSX wants its `Machines` and `Databases` folders |
| Commodore 64 | `C64` | `.d64`, `.t64`, `.prg`, `.crt`, `.tap`, `.d81`, `.m3u` | VICE x64 |  |
| Amiga | `AMIGA` | `.adf`, `.hdf`, `.lha`, `.ipf`, `.m3u`, `.zip` | PUAE 2021 | `kick34005.A500` etc. (optional; AROS is built in) |
| ZX Spectrum | `ZXS` | `.tzx`, `.tap`, `.z80`, `.sna`, `.dsk`, `.scl`, `.trd` | Fuse |  |
| Amstrad CPC | `CPC` | `.dsk`, `.cdt`, `.sna`, `.m3u` | Caprice32 |  |
| DOS | `DOS` | `.zip`, `.dosz`, `.exe`, `.com`, `.bat`, `.iso`, `.cue`, `.img`, `.conf` | DOSBox Pure |  |
| PC-98 | `PC98` | `.d98`, `.fdi`, `.hdi`, `.hdm`, `.fdd`, `.nhd`, `.thd`, `.m3u` | Neko Project II Kai | `np2kai/font.bmp` or `np2kai/FONT.ROM` (required), `np2kai/bios.rom` etc. |
| Sharp X68000 | `X68000` | `.dim`, `.xdf`, `.hdm`, `.hdf`, `.2hd`, `.m3u` | PX68k | `keropi/iplrom.dat` and `keropi/cgrom.dat` (required) |
| ScummVM | `SCUMMVM` | `.scummvm` | ScummVM |  |
| PICO-8 | `PICO8` | `.p8`, `.png` | fake-08, Retro8, PICO-8 | your own PICO-8's Raspberry Pi zip in `BIOS/PICO-8`, for the PICO-8 choice and Splore (optional) |
| TIC-80 | `TIC80` | `.tic` | TIC-80 |  |
| PlayStation Portable | `PSP` | `.iso`, `.cso`, `.pbp`, `.chd` | PPSSPP |  |

## On the card

| Folder | What goes there |
|---|---|
| `Games/<Folder>` | Your games, by the folder in the table above. A multi-disc game goes in once, as an `.m3u` playlist; swap discs from Gameplay in the game menu. An `.ips`, `.bps` or `.ups` patch with the same name as a cartridge ROM is applied on load. |
| `Labels/<Folder>` | A label for a game, as `<game>.png`. Game Art fills these in for you. Real carts and discs it fetches go in `Renders` beside them. Game info goes in `Info` beside them, as `<game>.txt`; Clear All Art leaves it. |
| `Saves/<Folder>`, `States/<Folder>` | Saves and save states, by system. Before a libretro game starts, its existing save is backed up in `Saves/<Folder>/.backups/` (newest five distinct copies). Saves and save states from KNULLI or RetroArch (`.srm`, `.state`, `.state1`, `.state.auto`) can be copied straight in: states are taken in once at boot, `.state.auto` as where the game resumes, and the originals moved to `States/<Folder>/Imported`. A state only loads on the core that made it. |
| `BIOS` | BIOS files, by the names in the table above, some in a folder of the core's. |
| `Wallpapers` | Your own wallpapers, PNG or JPG. |
| `Bezels/<Folder>` | Your own bezels, as PNGs with an optional `.info` or RetroArch `.cfg`. |
| `Shaders` | Single-pass RetroArch `.glsl` files, or a `.glslp` preset with its shader. |
| `Books`, `Manuals/<Folder>`, `Pictures`, `Music` | What the Books, Manuals, Gallery and Music apps read. Gallery plays videos from `Pictures` too. |
| `Ports` | Ports, laid out as PortMaster does. |
| `Downloads` | What the browser downloads. |
| `Cheats/<Folder>` | A game's cheats, as a RetroArch `.cht` named for it. |
| `Config/Cheats` | Which of a game's cheats are on, as `<Folder>/<game>.txt`. |
| `Config/Remaps` | Button maps: `All.txt`, `<SYSTEM>.txt` and `<SYSTEM>/<game>.txt`. |
| `Config/retroachievements` | Achievements earned offline, until the service confirms them. Keep it with your saves. |
| `Config/wireguard` | WireGuard tunnels, as wg-quick `.conf` files. |
| `Config/browser` | The browser's bookmarks, history, settings and cookies. Keep it private: the cookies are your sign-ins. |
| `Config/screenscraper.conf` | Your ScreenScraper login (`ssid=`, `sspassword=`), which you can also enter from Game Art's ScreenScraper row, optionally a preferred artwork region (`region=de` or a comma-separated list like `region=de,eu`, tried before the default `wor, us, eu, ss, jp` fallback), and optionally a developer ID (`devid=`, `devpassword=`) to use in place of the one built into the release. With a developer ID, Game Art asks ScreenScraper first. |
| `Config/romm.conf` | Your RomM server (`server=`), the device's sign-in to it (`token=`, `user=`, `device=`), whether art comes from unslot or RomM (`art=unslot` or `art=romm`), and whether saves sync with RomM (`saves=romm` or `saves=off`). Keep it private: the token lets anyone fetch your library. |
| `System` | unslot itself. Updates replace it whole. |

## A look around

<p align="center">
<img src=".github/resources/screenshots/unslot/network.png" width="49%" alt="The Network page: Wi-Fi, Bluetooth, Services, Updates and Game Art">
<img src=".github/resources/screenshots/unslot/game-art.png" width="49%" alt="Game Art, counting the labelled games on each shelf">
</p>
<p align="center">
<img src=".github/resources/screenshots/unslot/wallpaper.png" width="49%" alt="Picking a bundled wallpaper: the Lagoon Nebula">
<img src=".github/resources/screenshots/unslot/about.png" width="49%" alt="The About page's device sticker">
</p>

These are screenshots from an RG34XX SP.

## Devices

Every release ships a flashable card image for each of these eleven H700 models:

| | | |
|---|---|---|
| RG28XX | RG35XX Plus / 2024 | RG40XX H |
| RG34XX | RG35XX Pro | RG40XX V |
| RG34XX SP | RG35XX SP | RG CubeXX |
| RG35XX H | RG SP | |

One build runs on all of them: unslot reads the model from BaseOS at boot and lays itself out for
its panel, including the **RG CubeXX**'s square screen, where the shelf, menus and settings are laid
out at 720 by 720. It has been run on hardware on the **RG34XX SP**. If you try unslot on another
model, [open an issue](https://github.com/cloudwithax/unslot/issues) and say how it went.

A port to TrimUI's A133P handhelds, the Smart Pro, Brick and Brick Pro, is in progress on the
`a133p` branch. The Brick Pro boots with corrected screen cropping and user-confirmed Wi-Fi and Bluetooth.
[ports/a133p/README.md](ports/a133p/README.md).

## Building

Builds use [Task](https://taskfile.dev). The device build runs in an arm64 Debian container, natively or through Docker.

| Task | What it makes |
|---|---|
| `task dist:device` | The card tree in `dist-device`. |
| `task browser` | The web browser, from an `unslot-browser` checkout beside this one, into `vendor/browser`. Card trees and packs have the browser only once this has run. |
| `task dist:update` | The update pack, `MinUI.zip`. |
| `UNSLOT_DEV=1 task dist:update VERSION=v2.22.0-dev.1` | A development build, marked with tape in the footer, and its `.pak` to put on a custom update server. |
| `task image:device TARGET=rg34xxsp` | A whole card image to flash to TF1: BaseOS with unslot already on it (Linux only). |
| `task dist:a133p` | The card tree for TrimUI's A133P handhelds in `dist-a133p`, built from an H700 tree. In progress; see [ports/a133p/README.md](ports/a133p/README.md). |
| `task test` | The tests. |

## Credits

unslot is a fork of **[slot](https://github.com/BrandonKowalski/slot)** by Brandon T. Kowalski. Its skeuomorphic art is by **[Markus](https://github.com/MarkusMaribu)**, and the carts, shelves, link cable and most of what you see came from slot.

| Area | Credit |
|---|---|
| Operating system | unslot's [build](https://github.com/cloudwithax/BaseOS) of [BaseOS](https://github.com/pvaibhav/BaseOS) by pvaibhav |
| Emulation | [mGBA](https://mgba.io), [gpSP](https://github.com/libretro/gpsp), and the libretro cores in the systems table. The Dreamcast's [Nodosumi](https://github.com/cloudwithax/nodosumi) ships with each release, with Flycast as the other choice. The DS runs in Exophase's [DraStic](https://drastic-ds.com), by way of trngaje's [advanced_drastic](https://github.com/trngaje/advanced_drastic). PICO-8 carts play in jtothebell's [fake-08](https://github.com/jtothebell/fake-08); the native PICO-8, Splore and cart art come from keeponjammin's [slot-pico](https://github.com/keeponjammin/slot-pico). |
| Achievements | [rcheevos](https://github.com/RetroAchievements/rcheevos) (MIT), by way of machomano's slot fork (GPL-3.0) |
| Bezels | [R. Savant's Anbernic H700 Overlays](https://github.com/RighteousSavant/Anbernic-H700-Overlays), free for any H700 handheld. The default bezel is "Perfect GBA SP" by mugwomp93, by way of chrizzo-hb's knulli-bezels (CC BY-SA 4.0). |
| Apps | [MuPDF](https://mupdf.com)'s `mutool` (AGPL-3.0) reads PDFs and [FFmpeg](https://ffmpeg.org) (GPL) plays video. Ports run on [PortMaster](https://portmaster.games)'s runtime (MIT), with its [gptokeyb](https://github.com/PortsMaster/gptokeyb) and [gptokeyb2](https://github.com/PortsMaster/gptokeyb2) (GPL-2.0), [LÖVE](https://love2d.org) (zlib) and the tools it ships under their own licences, and Ubuntu's bash (GPL-3.0), zip, OpenAL Soft and mpg123 (LGPL-2.1), and Vorbis and Ogg (BSD) |
| Labels | Game Art's style follows [Cart Studio](https://github.com/BrandonKowalski/slot-cart-studio). Names come from [libretro-database](https://github.com/libretro/libretro-database) and art from libretro-thumbnails and [ScreenScraper](https://www.screenscraper.fr). |
| Services | [Syncthing](https://syncthing.net), [Tailscale](https://github.com/tailscale/tailscale), [wireguard-go](https://git.zx2c4.com/wireguard-go) and [spruceOS](https://github.com/spruceUI/spruceOS)'s Samba build, with glibc's libnsl from Ubuntu |
| Wallpapers | NASA, ESA, CSA and STScI; Poly Haven; ambientCG; and Luis Zuno. Each is credited in `System/licenses/wallpapers.txt`. |
| Type | Open Sans, and Nerd Fonts Symbols by Ryan L McIntyre |
| Sounds | The cart's sounds are slot's. The menu's are CC0 recordings from Freesound by 5ro4, Nekkowe, greatsoundstube and BenjaminNelan, credited in `System/licenses/sounds.txt`. |

Every licence, with gpSP's source, ships in `System/licenses/`.

## AI disclosure

Like slot, unslot is largely written by AI. unslot's additions were written with Claude, directed and tested on hardware by its maintainer. slot's own disclosure, and its author's reasons, are in [slot's README](https://github.com/BrandonKowalski/slot#ai-disclosure).

## Licence

GPL-3.0, as slot. See [LICENSE](LICENSE).
