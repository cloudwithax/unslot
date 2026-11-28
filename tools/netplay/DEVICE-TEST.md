# Netplay on two handhelds: how to test it on a Cube and an SP

Netplay runs one core twice, once on each device: the host runs player 1 on the core's port 0 and
the joiner player 2 on port 1, and the host's whole machine goes over the wire once at the start
(and again whenever the two are found to have parted). It is the same Wi-Fi link the GBA's link
cable uses: the host makes the `slotlink` access point, the joiner joins it, and the two talk over
TCP 7211 (`System/slotlink.sh`, `SLOT_LINK_PORT`). Nothing has to be configured for it and no core
option is set.

This file is for the integrator's device pass. It is not shipped on the card.

## What the two devices need

- The same unslot build on both (the handshake compares the protocol version).
- The same core for the system on both: the handshake compares what the core calls itself and its
  version, and refuses a pair that differs.
- Byte-identical game files. The handshake compares the file's length and a CRC32 of its bytes —
  all of them for a file up to 4 MB, the first and last megabyte of a disc image. The same game
  in another format (`.cue` and `.bin` against `.chd`) or another revision is another game.

## Buttons

| Action | Buttons |
| --- | --- |
| Open the link screen | hold SELECT, press MENU |
| Host / Join | LEFT and RIGHT swap the two, A picks the one shown |
| Start it | A on `Link` |
| Leave the screen | B |
| Switch cable / wireless | SELECT — only offered for a Game Boy Advance |
| Sessions overlay, or End Link | hold SELECT, press MENU once a session is up; A ends it |
| In-game menu (states, settings) | MENU on its own |

## The pass

1. Both: put the same game on the card, e.g. `Games/SNES/Super Mario World.sfc`, and open it
   (A on the cart on the shelf). Both must be running it before the session starts.
2. **Cube (host):** SELECT + MENU, then A on `Host`. The screen brings the radio up and then says
   it is looking for the other player.
3. **SP (joiner):** SELECT + MENU, press RIGHT to swap to `Join`, then A. Its radio scans for the
   host's access point for up to twenty seconds, twice.
4. Both screens go to the linked screen: the adapter seated in the port with the radio arcs over
   it. The game is running on both and each device's own pad drives its own player.
5. Play something where the two players are told apart (a fighting game, a co-op shooter): the
   Cube's pad must move player 1 on both screens, and the SP's pad player 2.
6. **Menus during a session:** MENU on the Cube opens the in-game menu and the SP's game keeps
   running (a session is never paused by a menu on one end); B steps back out. SELECT + MENU on
   both opens the session overlay.
7. **Ending it:** SELECT + MENU, then A, on the Cube. The SP says the link was ended and unplugs.
8. **A pair that cannot play** (do this once): host a SNES game on the Cube and join with a
   *different* SNES game on the SP. Both must refuse with a toast saying the other device plays
   another game, and neither screen may reach the linked state. Repeat with two cores for the
   same system set (e.g. Snes9x on one and Snes9x 2010 on the other, under Core in the in-game
   menu): the toast says the other device runs another core.
9. **A Game Boy Advance is unchanged** (do this once): host Pokémon Emerald on the Cube with
   mGBA and join on the SP. It must work exactly as before, and its log lines are the `slot:
   cable:` ones, not the netplay ones.
10. **A Game Boy says no** (do this once): open a Game Boy game (mGBA is its core) and press
    SELECT + MENU. It must say `No link support` and no session may start. Before this change the
    link screen opened and set the core's link option with no second machine behind it.

## What the log says (`Logs/slot.log`)

The session's own lines, in the order they come:

```
slot: netplay: player 1 on Snes9x 1.63, game 3f2a11c4 of 1048576 bytes   # the handshake, host
slot: netplay: player 2 on Snes9x 1.63, game 3f2a11c4 of 1048576 bytes   # and the joiner's
slot: netplay: agreed, running the same game                                      # both ends
slot: netplay: sending 2104 bytes of state                                        # host, once
slot: netplay: restored 2104 bytes at frame 0, running the host's game   # joiner
```

Then, every five seconds, one line an end:

```
slot: netplay: 300 presents, 0 stalled, 59.7 fps, 4.1 ms core (0.0 ms waiting) of 16.7 ms present, 298 frames linked, 1 desync checks, 0 resyncs
```

- `frames linked` counts up at the core's frame rate (about 60 a second) and is the proof the two
  machines are stepping together.
- `stalled` are the presents that could not run for want of the peer's input: a few at the start
  and none after that. A session that stalls steadily for 60 presents is dropped as a lost peer.
- `desync checks` are the memory comparisons, one every three seconds (180 frames); `resyncs`
  must stay at 0 in a session where both devices run the same game.

When the two do part, and how it is put right or given up on:

```
slot: netplay: the two games have drifted apart at frame 540, putting them back together
slot: netplay: player 2 asked for the game again                                  # joiner's end
slot: netplay: sending <n> bytes of state                                         # host's end
slot: netplay: restored <n> bytes at frame 541, running the host's game            # joiner's end
slot: netplay: the two games will not stay together, 4 checks apart at frame 720   # then unplugged
```

A refusal before anything is transferred, and what the screen says:

```
slot: netplay: refused: Rom      # the other device plays another game
slot: netplay: refused: Core     # another core, or another version of it
slot: netplay: refused: Protocol # another unslot
slot: netplay: refused: State    # the host's machine would not go into this core
```

A memory walk is 2 MB at most and happens once every three seconds, so its cost does not show in
`ms core`; if it ever does, the numbers to compare are `ms core` and `ms waiting` against
`ms present`, which should stay near 1 ms and 0 ms of 16.7 ms on the H700s.

## Running a session without touching the devices

`mklink.py` writes a shell script that plays one session on a handheld by pressing its buttons
for it: `tools/netplay/mklink.py host.sh host sleep:60` and `tools/netplay/mklink.py join.sh join`,
then, with the same game open on both, copy each to its device and start the two at about the
same time (`sh host.sh` on the Cube, `sh join.sh` on the SP). The host ends the link after the
steps; both then wait for the home Wi-Fi to come back. Each writes what happened, with the
session's log lines, to `.sfverify/result.txt` on its card. The script's docstring has the rest.
