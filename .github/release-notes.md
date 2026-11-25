## Changes

- **Playtime & RetroShelf**: every game you play — DS, PSP and PICO-8 included — is timed while actively playing and shown beside its name on the shelf once played. A new **Playtime** screen ranks your games with totals, play counts and last-played dates, and Settings → Online → **RetroShelf** links the handheld by QR code to sync sessions automatically when online (with offline sessions queued until Wi-Fi is back).
- **Two-player netplay**: Wi-Fi netplay across 25 two-controller systems (NES, FDS, SNES, Genesis, Master System, SG-1000, Sega CD, 32X, PC Engine/CD/SuperGrafx, PlayStation, Arcade, CPS-1/2/3, Neo Geo/CD, Atari 2600/5200/7800, ColecoVision, Intellivision, Odyssey² and MSX). Hold Select and press Menu in a game to Host or Join; versions and game files are checked before play, and drift is resynced from the host. Game Boy and Game Boy Color now report no link instead of opening a dead link screen.
- **Shelf letter picker**: hold Left or Right on the shelf for three seconds to open a frosted-glass letter grid (`#` and A–Z) and jump straight to any letter on that shelf.
- **Built-in apps & Upload from Phone**: Files, Gallery, Books, Manuals and Music each get their own screen, with copy, cut, paste, rename, delete and new folders in Files, cover art and transport controls in Music, and thumbnail grids in Gallery and Books. Upload from Phone now takes any file or whole folder, sorting games and media into place or sending to a folder you pick on the card.
- **About & clock recovery**: About now shows a live support panel under the sticker with the release, handheld and chip, OS/kernel, hostname, Wi-Fi IP, battery state and a card storage meter. The clock is saved to `Config/clock` and restored after a flat battery (then settled from a plain HTTP `Date` reply once Wi-Fi is up), without overriding a clock set by hand.
- **PSP launch & update progress**: a PSP game's UMD now spins inside its caddy and fades to black before PPSSPP opens. Update downloads hold their progress while moving into place and show a Verifying state while signatures and checksums are checked, and BaseOS downloads keep the handheld awake.
- **Fixes**: PlayStation games have their memory cards again (cores now receive their declared defaults for options slot leaves unset), a hung core no longer locks up the handheld past 30 seconds, and File sharing advertises named streams so clients like the iOS/iPadOS Files app no longer open the card read-only.

The full list is in [CHANGELOG.md](https://github.com/cloudwithax/unslot/blob/$TAG/CHANGELOG.md).

## New card: flash the image

The `.img.zip` files are images of a whole card: BaseOS, the small Linux these handhelds start from, with unslot already set up on it. **Flashing one erases everything on the card.**

1. **Pick the image for your handheld.** It is at the bottom of this page under Assets; you need a few minutes after the release for them all to appear.

   | Handheld | Image |
   |---|---|
   | RG28XX | `unslot-$TAG-rg28xx.img.zip` |
   | RG34XX | `unslot-$TAG-rg34xx.img.zip` |
   | RG34XX SP | `unslot-$TAG-rg34xxsp.img.zip` |
   | RG35XX Plus, RG35XX 2024 | `unslot-$TAG-rg35xxplus.img.zip` |
   | RG35XX H | `unslot-$TAG-rg35xxh.img.zip` |
   | RG35XX Pro | `unslot-$TAG-rg35xxpro.img.zip` |
   | RG35XX SP | `unslot-$TAG-rg35xxsp.img.zip` |
   | RG40XX H | `unslot-$TAG-rg40xxh.img.zip` |
   | RG40XX V | `unslot-$TAG-rg40xxv.img.zip` |
   | RG CubeXX | `unslot-$TAG-rgcubexx.img.zip` |
   | RG SP | `unslot-$TAG-rgsp.img.zip` |

2. **Flash it to a microSD card** with [balenaEtcher](https://etcher.balena.io) or [Raspberry Pi Imager](https://www.raspberrypi.com/software/) (choose *Use custom* and pick the file). Both take the `.img.zip` as it is. Any other flasher works too once you unzip it to the `.img` inside. Any size of card will do: the first start grows unslot's space to fill it.
3. **Put the card in TF1**, the slot your handheld starts from, and switch it on. The first start takes a minute or two while the card is set up, then unslot comes up.
4. **Add your games over Wi-Fi.** The image's unslot space is ext4, not FAT, so a reset in the middle of a copy cannot corrupt it. Windows and macOS cannot open it, and Windows may offer to format it: say no. Instead, in Settings → Network → Services, turn on File sharing and open `\\<handheld's address>` (Windows) or `smb://<handheld's address>` (macOS), or turn on Syncthing and share folders with it. Each system goes in its own folder (`Games/GBA`, `Games/SNES`, `Games/PSP` and so on, all listed in the [README](https://github.com/cloudwithax/unslot#systems)), and BIOS files in `BIOS`. Names must match in case: `Games/GBA`, not `games/gba`.

## Already running unslot

Settings → Online → Updates downloads `unslot-$TAG.pak` and installs it when you restart. Or copy `unslot-$TAG.pak` to the root of the card yourself and restart with the power connected. unslot installs it only if it is a signed unslot release; your games, saves and settings stay.

## TrimUI A133P (Brick Pro, Brick, Smart Pro)

- **New card:** unzip `unslot-$TAG-a133p.zip` and copy everything in its `unslot-$TAG-a133p` folder, the hidden `.tmp_update` folder too, to the root of a FAT32 or exFAT card, then boot the handheld with it. It runs on TrimUI's stock firmware in place of its own frontend.
- **Already running unslot:** Settings → Online → Updates installs `unslot-$TAG-a133p.pak`.

## Already running BaseOS, or slot

- **slot:** copy `MinUI.zip` to the root of the card and restart with the power connected. BaseOS swaps slot for unslot before it starts, and your games, saves and settings stay.
- **BaseOS with another frontend:** copy the contents of the `unslot-$TAG` folder in `unslot-$TAG-h700.zip` to the root of its `BASEOS` drive, or of a card in TF2.

---

unslot is a fork of [slot](https://github.com/BrandonKowalski/slot) by Brandon T. Kowalski. Emulation by mGBA (MPL-2.0), gpSP (GPL-2.0) and libretro cores; every licence, and the source of the cores built for unslot, is in `System/licenses/`.
