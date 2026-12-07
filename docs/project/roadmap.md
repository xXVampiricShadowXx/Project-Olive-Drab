# Project Roadmap

This roadmap gives Project Olive Drab a sequence of manageable design phases. A phase is complete when it has produced something specific and usable, not merely when every related idea has been discussed.

The phases are deliberately broad. Rules will change during playtesting, so this roadmap is a guide rather than a promise that every step will happen only once.

This page is also the one place for project status and history. The [README](../../README.md) only points players, GMs, and contributors to their starting pages.

Olive Drab has two tracks: the tabletop prototype, which the six phases below describe, and a video game, whose milestones are under [Current status](#current-status).

## Current status

The **video game** is the active track: a persistent, real-time Olive Drab with a Rust rules engine and server and a Godot client. The **tabletop prototype** is on hold, because its first human test won't run soon. Its packet stays ready in the repository.

### The video game

Stage 1 is done. The rules engine plays a whole scripted day on a real 10 km map of Sejny, a town in the Suwałki Gap, with fog of war for each side. The [game code guide](../../crates/README.md) explains how to run it. Where the rules leave a call to the game master, the engine uses a placeholder formula that the rule owner has not decided yet. The guide lists them, with every open question.

#### Next: a playable prototype

The prototype is ready when a Sejny world runs for a week on the owner's machine without anyone watching it, friends on both sides play it through a desktop client, and they come back. Six milestones lead there, in this order:

| Milestone | What it adds | Gate | Status |
| --- | --- | --- | --- |
| 1. Live engine | Orders at any moment; worlds that run for days, with night, recovery and reinforcements; saving and resuming | A seven-day world runs unattended, resumes from a save unchanged, and never gets stuck | Next |
| 2. World server | A server for one world, a versioned protocol, seats locked to a side, and invite codes | Two test clients play a day over the network, and neither receives anything its side couldn't know | Planned |
| 3. Desktop client | The Godot client: the map, your units, reported enemies, objectives, orders, reports and alerts | A player plays a whole Sejny day in real time in the client, against a scripted enemy | Planned |
| 4. People and the chain of command | A leader character for every unit, player-written character sheets, and orders and reports that travel the chain with delays | Any computer-run choice can be explained from that character's sheet and what they knew | Planned |
| 5. Computer commander | An AI commander who is a character, sees only its own side's picture, and holds any empty seat | It wins some and loses some, and never reads hidden information | Planned |
| 6. Persistent Sejny | Hold to win with a deadline, accounts, deputies and alerts while players are away, and client builds for Windows, macOS and Linux | A week unattended with no stuck states, and players come back | Planned |

Later stages are not part of the prototype: several command levels across the Suwałki Gap, Steam and phone releases with crossplay, and logistics, economy and diplomacy.

### The tabletop prototype (on hold)

Phase 3's first-test packet is assembled for live, supervised testing. The four audited rule-owner clarifications are incorporated in the current packet through the merged [audit-cleanup pull request](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/168) and recorded in the [Rule-Owner Decisions](../decisions/rule-owner-decisions.md) page. Phase 4 AI rules-testing preparation is also complete. Human-playtest validation, including the communication/order dry run and the first focused human playtest, is still pending.

#### When the first human test resumes

The first task is to use the packet documents to run the first complete, infantry-only **one-day human test**:

- One town-scale map and two opposing infantry companies.
- Commander role sheets, the [prototype roleplay layer](../reference/prototype/roleplay.md), and a game-master setup checklist.
- The order form, timing aids, report format, and filtered map procedure.
- One active scenario day from 08:00–22:00, ending after the Day 1 control-state check. The first human test ends at Day 1, 22:00 rather than starting another scenario day.

The balanced asymmetric hidden starting zones and readiness conditions remain part of the packet procedure, and exact calendar dates remain intentionally unspecified.

#### Ready in the repository

The packet is intentionally documentation-first and live-supervised. None of these documents claims that external setup or player actions are complete.

- **The packet**, catalogued in the [prototype packet](../reference/prototype/index.md#prototype-packet) section of the governing sources. It includes the authoritative Brackenford town-map and terrain-sector specification and the prototype contact procedure.
- **Entry points:** [Learn to play](../learn/index.md) for commanders and observers, [GM preparation](../gm/index.md), and the [first human test quick start and acceptance crosswalk](../gm/test-scope-and-acceptance.md#quick-start-and-acceptance). None of them adds rules.
- **The [Phase 4 AI packet](../history/rehearsals/phase-4-ai-rules-operations-playtest.md)**, which provides a one-day rehearsal and broader continuity exercises without claiming simulation results.
- **The human-test readiness package**, listed under [preparation tooling](../gm/index.md#preparation-tooling) in the GM route: a reproducible packet manifest, Discord/map/record checks, a separate communication rehearsal, participant consent and safety guidance, a release-preparation guide, a stable snapshot procedure, a solo seven-day rehearsal for multi-day continuity, reusable registers, external setup and notification checks, participant onboarding, and a feedback-to-decision framework.

#### Left before the first human test

External setup and human participation are separate readiness checks and are not implied by repository completion. They are tracked in GitHub issues, which are on hold while the test waits:

- [ ] Configure the Discord server with roles, GM-visible role-based channels, and notifications ([#14](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/14)).
- [ ] Prepare the shared digital player-facing Brackenford map and filtered views ([#15](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/15)). No map method is chosen yet: the static renderer from pull request 188 was retired on 6 December 2026. The human leak test and dry run are still pending.
- [ ] Confirm the human playtest roster, applicable succession arrangements, and consent briefing ([#16](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/16)).

Then, using the packet:

- [ ] Complete the initial briefing.
- [ ] Run the communication/order dry run.
- [ ] Pass the final GM preflight.

## Phase 1: Establish the design foundation

**Goal:** Agree on what kind of game we are making.

**Deliverables:**

- Project brief
- Design principles
- Initial player roles
- Initial target player count and session length
- List of major open questions

**Exit test:** We can explain the game's intended experience in a few sentences without describing dozens of rules.

**Status:** In progress — prototype roles and scale clarified

## Phase 2: Define the core experience

**Goal:** Describe the decisions and activities that make Olive Drab distinct.

**Deliverables:**

- Core game loop
- Real-time clock concept
- Command and communication concept
- Game master responsibilities and authority
- Player and game master division of calculations
- Information and fog-of-war concept
- Separate master-map and commander-map procedures
- Action timing factors, including terrain and weather
- Draft victory and loss conditions

**Exit test:** We can describe what each role does during a typical five-minute portion of a game.

**Status:** Complete for the prototype draft

## Phase 3: Build the smallest playable prototype

**Goal:** Make a deliberately tiny version that can be played in live, supervised sessions with maps, written orders, communication channels, and a game master.

**Deliverables:**

- One small town-scale scenario
- A fictionalized near-future NATO-Russia asymmetric matchup
- A documented seven-day campaign-capable scenario clock, with a one-day first-human-test scope
- A daytime-active, nighttime-frozen procedure for multi-day play
- One map showing a town and surrounding terrain
- Two opposing sides
- One commander per side
- One game master guide
- One infantry company per side
- Commander role sheets
- Lightweight prototype roleplay layer for commander identity, relationships, NPC framing, and safety boundaries
- A quick-reference movement and routine-actions aid
- Basic movement and conflict rules
- A prototype combat and contested-action procedure with contact triggers, response windows, and graduated outcomes
- A simple method for estimating action time
- Infantry-only forces for the first test
- A live order and communication procedure
- A short setup and rules document

**Exit test:** People unfamiliar with the project can play a complete test session using only the prototype materials.

**Status:** Packet assembled for supervised testing — the four audited rule-owner clarifications are merged and recorded in [Rule-Owner Decisions](../decisions/rule-owner-decisions.md); human-test validation remains pending.

## Phase 4: Run focused playtests

**Goal:** Find out whether the core experience works during live, supervised sessions.

**Deliverables:**

- Playtest procedure
- Playtest reports
- List of observed problems
- Revised rules after each test

**Exit test:** The game creates meaningful decisions, roles depend on one another, and the real-time structure adds useful pressure rather than confusion.

**Status:** Preparation complete — AI rules-testing packet ready; first human test is scoped to one active day

## Phase 5: Expand the rules carefully

**Goal:** Add depth only where playtests show that it improves the game.

**Possible additions:**

- More map scales
- Logistics and supply
- Diplomacy and national resources
- Intelligence and reconnaissance
- Counter-intelligence and cyberwarfare
- Morale and readiness
- Real-time combat engagements with evolving reports and commander decision windows
- Additional scenarios and factions

Additional command levels are not a Phase 5 addition: the full-game hierarchy is already defined from Combatant Command/equivalent region or theater through Fireteam/Crew. Later tests may exercise those already-defined command levels and their immediate subordinate units; the first human test remains Company → Echelon.

**Exit test:** Each new system has a clear purpose and has been tested separately or as part of a complete scenario.

**Status:** Planned

## Phase 6: Prepare a player-facing ruleset

**Goal:** Turn the tested design into something other people can learn and run.

**Deliverables:**

- Organized rulebook
- Scenario book
- Player aids
- Setup checklist
- Glossary
- Version history

**Exit test:** A new group can prepare and play without the designer explaining every step personally.

**Status:** Planned

## How we will work within a phase

For each phase:

1. Define a small question or deliverable.
2. Write the simplest version that could answer it.
3. Test it or review it.
4. Record what we learned.
5. Revise the design.
6. Move forward only when the phase's exit test is good enough.

“Good enough” is intentional. A real-time campaign becomes clear through repeated testing, not through trying to perfect the first draft.

## History

This is the short version. The linked pull requests hold the detail.

- **September 2026: foundation and packet.** Phases 1 and 2 produced the [design foundation](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/3) and the [core experience](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/4). Pull requests 5–9 built the Phase 3 packet: the playable prototype, the Brackenford map, combat and standing behaviors, pre-play setup, and the roleplay layer. The [Phase 4 AI rules packet](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/10) and its [Brackenford dry run](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/12) followed, then the human-playtest readiness package and pre-test tooling (pull requests 17–19).
- **September 2026: audit rounds.** Pull requests 20–167 fixed inconsistencies across the packet. Along the way they defined the full command hierarchy ([#35](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/35), [#86](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/86), [#99](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/99)), recorded the [situation-band rehearsal](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/44), and [marked the AI dry run as historical](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/112) once later rule changes superseded it.
- **October 2026: clarifications and player docs.** The [audit-cleanup pull request](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/168) incorporated the four audited rule-owner clarifications. The [quick start](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/169) and the [player playtest packet](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/172) were added, and the decisions from issue [#173](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/issues/173) were recorded in pull requests 174 and 177–181.
- **October 2026: setup preparation.** The [Discord and shared-map build sheets](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/182) were added and then refined in pull requests 183, 184, 186, and 187. The [static map renderer](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/188) was added for issue #15.
- **December 2026: onboarding.** The documentation was [regrouped by audience](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/191), with a three-page Learn to play route for commanders. The README became a short router for players, GMs, and contributors, and project status moved to this page.
- **December 2026: the video game.** Work began on a persistent, real-time video game. The [game concept moved to a real-world setting](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/194), the [code moved to the AGPL](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/195), and the [rules engine](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/196) began stage 1. The [Sejny terrain map](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/200) and pull requests 201–205 added free movement, sight and contact, and objectives through a whole day. Pull requests 207–210 moved the last Python and HTML tools to Rust and retired the static map renderer.
