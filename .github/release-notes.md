## Install this with Reload, not Restart

**Do not press Restart to Install, restart or shut down.** The unslot you have now may already have downloaded a BaseOS update that cannot open cards flashed from an unslot image, and a restart installs it before this release can stop it.

1. Download this update, then press B until you are back at the Settings list.
2. Open **Power**, below Playtime, and choose **Reload unslot**.
3. The screen says RELOADING for about 4 minutes. Keep the power connected and do not switch it off.

Reload installs only unslot, which then sets that BaseOS update aside for good. Once this release is running, restarting is safe again. The install needs about 2 GB free on the card before the download.

Already at `WRONG CARD FORMAT`? Do not reflash or format the card: your games and saves are still on it. If your handheld has a second card slot, [unslot's own BaseOS 1.7.2.1](https://github.com/cloudwithax/BaseOS/releases/tag/v1.7.2.1) on a spare card should bring it back: the steps are on that page.

## Changes

- **Custom update servers**: Settings → Online → Updates → **Update Server** takes unslot's updates from another repository's releases, for trying builds in development. Type `owner/repo` for GitHub, or an `https://` link to a repository on GitHub, GitLab, Gitea or Forgejo. unslot looks there first and turns away anything that is not a repository with a release for your handheld, then warns that going back to official could break before it changes anything. BaseOS updates do not change with it.
- **Restore official updates**: the same row goes back to unslot's own releases, and offers the latest one in place of a custom build even if its version is lower.
- **Development builds are marked**: a build made with `UNSLOT_DEV=1` has black and yellow tape along the footer with `DEV BUILD` and its version.
- **Browser**: a web browser app on H700 handhelds, with the address bar on screen: move the pointer up to it with the D-pad or stick, press A, and type on a keyboard docked under the page. Its start page has your bookmarks and the pages you visited last. It keeps the Servo engine of [RetSurf](https://github.com/mxmgorin/retsurf), by mxmgorin, under unslot's own interface. Its source is at [cloudwithax/unslot-browser](https://github.com/cloudwithax/unslot-browser).
- **BaseOS updates come only from unslot's own BaseOS now**, which opens the ext4 cards unslot's images make. The original project's 1.7.1 and later do not, and stop at `WRONG CARD FORMAT`. One already waiting on the card is set aside as soon as this release starts.
- **DS shoulder buttons and menu**: L and R reach DS games, which had lost them to unslot's picture size, and Select + X opens DraStic's menu, or PPSSPP's in a PSP game, instead of unslot's Core Options.
- **The only game on a card can be left**: with one game on the card, Exit Game is in the menu and holding Menu goes back to the shelf, where Settings and Power are. The card still starts straight into the game.
- **PortMaster ports get their controls back**: the SDL they run on turned away the handheld's own pad and every other controller, and never read the keyboard gptokeyb types on for ports that are played with keys.
- **DraStic's own menu answers at once**: each press in it took up to four seconds.
- **PPSSPP's own menu is shown whole**: Select + X showed only the middle of it on every screen taller than the PSP's, with Continue and Settings cut off.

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

Settings → Online → Updates downloads `unslot-$TAG.pak`; then choose Settings → Power → Reload unslot to install it. Or copy `unslot-$TAG.pak` to the root of the card over File sharing and reload the same way. unslot installs it only if it is a signed unslot release; your games, saves and settings stay.

## TrimUI A133P (Brick Pro, Brick, Smart Pro)

- **New card:** unzip `unslot-$TAG-a133p.zip` and copy everything in its `unslot-$TAG-a133p` folder, the hidden `.tmp_update` folder too, to the root of a FAT32 or exFAT card, then boot the handheld with it. It runs on TrimUI's stock firmware in place of its own frontend.
- **Already running unslot:** Settings → Online → Updates installs `unslot-$TAG-a133p.pak`.

## Already running BaseOS, or slot

- **slot:** copy `MinUI.zip` to the root of the card and restart with the power connected. BaseOS swaps slot for unslot before it starts, and your games, saves and settings stay.
- **BaseOS with another frontend:** copy the contents of the `unslot-$TAG` folder in `unslot-$TAG-h700.zip` to the root of its `BASEOS` drive, or of a card in TF2.

---

unslot is a fork of [slot](https://github.com/BrandonKowalski/slot) by Brandon T. Kowalski. Emulation by mGBA (MPL-2.0), gpSP (GPL-2.0) and libretro cores; every licence, and the source of the cores built for unslot, is in `System/licenses/`.
