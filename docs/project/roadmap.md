# Project Roadmap

This roadmap gives Project Olive Drab a sequence of manageable design phases. A phase is complete when it has produced something specific and usable, not merely when every related idea has been discussed.

The phases are deliberately broad. Rules will change during playtesting, so this roadmap is a guide rather than a promise that every step will happen only once.

This page is also the one place for project status and history. The [README](../../README.md) only points players, GMs, and contributors to their starting pages.

## Current status

Phase 3's first-test packet is assembled for live, supervised testing. The four audited rule-owner clarifications are incorporated in the current packet through the merged [audit-cleanup pull request](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/pull/168) and recorded in the [Rule-Owner Decisions](../decisions/rule-owner-decisions.md) page. Phase 4 AI rules-testing preparation is also complete. Human-playtest validation, including the communication/order dry run and the first focused human playtest, is still pending.

### Next: the first human test

The immediate task is to use the packet documents to run the first complete, infantry-only **one-day human test**:

- One town-scale map and two opposing infantry companies.
- Commander role sheets, the [prototype roleplay layer](../reference/prototype/roleplay.md), and a game-master setup checklist.
- The order form, timing aids, report format, and filtered map procedure.
- One active scenario day from 08:00–22:00, ending after the Day 1 control-state check. The first human test ends at Day 1, 22:00 rather than starting another scenario day.

The balanced asymmetric hidden starting zones and readiness conditions remain part of the packet procedure, and exact calendar dates remain intentionally unspecified.

### Ready in the repository

The packet is intentionally documentation-first and live-supervised. None of these documents claims that external setup or player actions are complete.

- **The packet**, catalogued in the [prototype packet](../reference/prototype/index.md#prototype-packet) section of the governing sources. It includes the authoritative Brackenford town-map and terrain-sector specification and the prototype contact procedure.
- **Entry points:** [Learn to play](../archive/tabletop/learn/index.md) for commanders and observers, [GM preparation](../archive/tabletop/gm/index.md), and the [first human test quick start and acceptance crosswalk](../archive/tabletop/gm/test-scope-and-acceptance.md#quick-start-and-acceptance). None of them adds rules.
- **The [Phase 4 AI packet](../archive/tabletop/history/rehearsals/phase-4-ai-rules-operations-playtest.md)**, which provides a one-day rehearsal and broader continuity exercises without claiming simulation results.
- **The human-test readiness package**, listed under [preparation tooling](../archive/tabletop/gm/index.md#preparation-tooling) in the GM route: a reproducible packet manifest, Discord/map/record checks, a separate communication rehearsal, participant consent and safety guidance, a release-preparation guide, a stable snapshot procedure, a solo seven-day rehearsal for multi-day continuity, reusable registers, external setup and notification checks, participant onboarding, and a feedback-to-decision framework.

### Left before the first human test

External setup and human participation are separate readiness checks and are not implied by repository completion. They are tracked in GitHub issues:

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
