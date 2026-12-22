# Project Roadmap

Olive Drab is a persistent, real-time video game set in a present-day World War III, built as a Rust rules engine and server with a Godot client. This roadmap gives it a sequence of stages, each testable on its own. It is also the one place for project status and history. The [README](../../README.md) only points people to their starting pages.

A stage or milestone is complete when it has produced something specific and usable and has passed its gate, not merely when every related idea has been discussed. Rules will change as the game is played, so this roadmap is a guide rather than a promise that every step will happen only once.

## Current status

Stage 1 is done. The rules engine plays a whole scripted day on a real 10 km map of Sejny, a town in the Suwałki Gap, with fog of war for each side. The [game code guide](../../crates/README.md) explains how to run it. Where the rules leave a call to the game master, the engine uses a placeholder formula that the rule owner has not decided yet. The guide lists them, with every open question.

Milestone 1 of the playable prototype, the live engine, is done too. A world takes orders at any moment and runs for days, with night, recovery out of contact and reinforcements. It saves as it goes, catches up after downtime, and passed its gate on a scripted Sejny week.

Milestone 2, the world server, is done as well. A world runs on the owner's machine, and players join it over the network with an invite code, each in a seat locked to one side. Each seat gets only what its side knows: two bots played a Sejny day against each other over the network, and neither learned anything its side couldn't know. Milestone 3, the desktop client, is built and waits on its gate. It starts a Sejny day to play alone, or joins a world that somebody serves. It shows the world on the map as a side knows it, and gives orders, with alerts for contacts that wait on the player. CI builds it for Windows, macOS and Linux, packaged with the program that runs worlds, and [Play a Sejny day](../play.md) says how to play. Its gate is the owner playing a whole Sejny day in it, against the scripted Russian attack.

Players can [send private playtest feedback](../play.md#send-playtest-feedback) from the desktop client. They can mark a moment during play, report a problem with steps to repeat it, share an idea or send the result of a finished day.

The tabletop prototype was dropped on 7 December 2026, so its human test will not run. The engine still plays the tabletop's [prototype rules](../reference/prototype/index.md).

### Next: a playable prototype

The prototype is ready when a Sejny world runs for a week on the owner's machine without anyone watching it, friends on both sides play it through a desktop client, and they come back. Six milestones lead there, in this order:

| Milestone | What it adds | Gate | Status |
| --- | --- | --- | --- |
| 1. Live engine | Orders at any moment; worlds that run for days, with night, recovery and reinforcements; saving and resuming | A seven-day world runs unattended, resumes from a save unchanged, and never gets stuck | Done |
| 2. World server | A server for one world, a versioned protocol, seats locked to a side, and invite codes | Two test clients play a day over the network, and neither receives anything its side couldn't know | Done |
| 3. Desktop client | The Godot client: the map, your units, reported enemies, objectives, orders, reports and alerts | A player plays a whole Sejny day in real time in the client, against a scripted enemy | In progress |
| 4. People and the chain of command | A leader character for every unit, player-written character sheets, and orders and reports that travel the chain with delays | Any computer-run choice can be explained from that character's sheet and what they knew | Planned |
| 5. Computer commander | An AI commander who is a character, sees only its own side's picture, and holds any empty seat | It wins some and loses some, and never reads hidden information | Planned |
| 6. Persistent Sejny | Hold to win with a deadline, accounts, deputies and alerts while players are away, and client builds for Windows, macOS and Linux | A week unattended with no stuck states, and players come back | Planned |

## Stages

| Stage | What it builds | Gate | Status |
| --- | --- | --- | --- |
| 1. Rules engine | The rules as Rust code with seeded dice, a formula for every call a game master makes, and the Sejny map | A scripted day runs start to finish with no call left for a person | Done |
| 2 to 4. Playable prototype | People, a computer commander, the desktop client and a persistent Sejny world: the six milestones above | A week unattended with no stuck states, and players come back | Next |
| 5. The full chain of command | Battalion and brigade worlds across the Suwałki Gap, with players at several echelons | Dozens of players in one world, and computer commanders feel believable | Planned |
| 6. Steam, then phones | A Steam release, then iOS and Android builds of the same client, on the same servers, with full crossplay | A phone player and a desktop player hold the same command on equal terms | Planned |
| 7. Grand strategy | Theater maps, logistics, civilian roles, economy, and diplomacy that can end a war | Not set yet | Planned |

## How we work

For each milestone:

1. Define a small deliverable and its gate.
2. Build the simplest version that could pass the gate.
3. Test it: computer-run days first, then play.
4. Record what we learned.
5. Revise.
6. Move on when the gate is good enough.

"Good enough" is intentional. A real-time game becomes clear through repeated play, not through trying to perfect the first draft.

## History

This is the short version. The linked pull requests hold the detail.

- **September 2026: foundation and packet.** Phases 1 and 2 produced the [design foundation](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/3) and the [core experience](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/4). Pull requests 5–9 built the Phase 3 packet: the playable prototype, the Brackenford map, combat and standing behaviors, pre-play setup, and the roleplay layer. The [Phase 4 AI rules packet](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/10) and its [Brackenford dry run](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/12) followed, then the human-playtest readiness package and pre-test tooling (pull requests 17–19).
- **September 2026: audit rounds.** Pull requests 20–167 fixed inconsistencies across the packet. Along the way they defined the full command hierarchy ([#35](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/35), [#86](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/86), [#99](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/99)), recorded the [situation-band rehearsal](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/44), and [marked the AI dry run as historical](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/112) once later rule changes superseded it.
- **October 2026: clarifications and player docs.** The [audit-cleanup pull request](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/168) incorporated the four audited rule-owner clarifications. The [quick start](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/169) and the [player playtest packet](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/172) were added, and the decisions from issue [#173](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/173) were recorded in pull requests 174 and 177–181.
- **October 2026: setup preparation.** The [Discord and shared-map build sheets](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/182) were added and then refined in pull requests 183, 184, 186, and 187. The [static map renderer](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/188) was added for issue #15.
- **December 2026: onboarding.** The documentation was [regrouped by audience](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/191), with a three-page Learn to play route for commanders. The README became a short router for players, GMs, and contributors, and project status moved to this page.
- **December 2026: the video game.** Work began on a persistent, real-time video game. The [game concept moved to a real-world setting](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/194), the [code moved to the AGPL](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/195), and the [rules engine](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/196) began stage 1. The [Sejny terrain map](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/200) and pull requests 201–205 added free movement, sight and contact, and objectives through a whole day. Pull requests 207–210 moved the last Python and HTML tools to Rust and retired the static map renderer.
- **7 December 2026: the tabletop ends.** The tabletop prototype was dropped for the video game. Its phases 1 and 2 had produced the design foundation and core experience, which the game keeps. Phase 3 assembled the first-test packet and Phase 4 prepared AI rules-testing, but the human test never ran, and phases 5 and 6 never started.
- **7 December 2026: the live engine.** Milestone 1 brought [orders at any moment](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/214), [saving a world and resuming it](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/215), [day and night from the real sun](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/216), and [observing, reorganizing and recovery](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/217). The [Sejny week](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/218) passed the milestone's gate.
- **8 December 2026: the world server.** Milestone 2 brought [a versioned protocol and a view of the world for each side](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/219), [a server with seats locked to a side, invite codes and a bot client](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/220), and [looks on a fixed beat](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/221), so that a report's timing gives nothing away about the enemy. The leak tests found five ways the engine let a side learn what it couldn't know, and all five are closed. Two bots playing a Sejny day against each other over the network passed the milestone's gate.
