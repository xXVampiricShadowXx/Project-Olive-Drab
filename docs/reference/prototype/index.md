# Governing prototype sources and packet materials

> These rules were written for the tabletop game, which was dropped in
> December 2026. The video game's rules engine plays them, standing in for
> the game master. Where they leave a call to the game master's judgment,
> the engine uses a placeholder formula: see the
> [game code guide](../../../crates/README.md#placeholder-formulas). The
> learning and GM pages linked below are [archived](../../archive/tabletop/index.md).

This catalog preserves the prototype's rule coverage and full packet.
It is not a required cover-to-cover player course:
[players learn here](../../archive/tabletop/learn/index.md), and
[GMs prepare here](../../archive/tabletop/gm/index.md#prepare-in-this-order).
Use the rule documents below as authority, not learning summaries.

## Rules coverage

This is the working outline for the rules. A section is not complete until it has been written clearly and tested in an actual player-and-game-master session.

For the current prototype, a checked item means the topic is covered sufficiently
for the first playable packet; it does not mean the rule has been empirically
validated. An unchecked item is either intentionally deferred or still needs
human-playtest validation. It is not a blocker for the current infantry-only
prototype unless a specific scenario rule requires it. Recorded clarifications
are listed on the [Rule-Owner Decisions](../../decisions/rule-owner-decisions.md) page.

### Rules coverage: Foundation

- [x] Game objective and victory — see the [rule-owner decisions](../../decisions/rule-owner-decisions.md) for the clarified withdrawal and Evacuation cases.
- [x] Player count and role assignment
- [x] Setup
- [x] Definitions and terminology used by the prototype
- [x] Safety, tone, and historical-fiction boundaries

### Rules coverage: Time and communication

- [x] How the real-time clock works
- [x] When the clock can pause
- [x] How players communicate
- [x] How orders are issued, recorded, delayed, or misunderstood
- [x] How rules questions are handled during live play

### Rules coverage: Information

- [x] What information is public
- [x] What information is private
- [x] Basic observation and reconnaissance for the prototype
- [x] Fog of war and uncertainty
- [x] Reports and information delay

### Rules coverage: Command and roles

- [x] Authority of each role in the prototype
- [x] Responsibilities of each role
- [x] What happens when roles disagree
- [x] What players can do without permission
- [ ] How command structure changes at different map scales

### Rules coverage: Operations

- [x] Movement
- [x] Position and terrain
- [ ] Supply and logistics beyond the prototype resupply action
- [x] Combat — prototype procedure in [Prototype Combat and Contested Actions](contact-and-combat.md)
- [ ] Morale and readiness as a broader system
- [ ] Reinforcements and replacements
- [ ] Non-combat operations beyond the prototype procedures

### Rules coverage: Strategy and resolution

- [ ] Diplomacy
- [ ] Economy and national resources
- [ ] Political consequences
- [ ] Public opinion or legitimacy
- [ ] Scenario events
- [x] Victory, defeat, and negotiated outcomes for the prototype scope

### Rules coverage: Playtesting

- [x] First playable scenario
- [x] Playtest procedure
- [x] Feedback questions
- [ ] Version history

## Prototype packet

This is the **assembled packet** for the **first human test**: one company
vs. one company, one company commander per side, and one GM, on Day 1 only.
The [GM route](../../archive/tabletop/gm/index.md#prepare-in-this-order) sets the order of
preparation. Project status is in the [roadmap](../../project/roadmap.md).

### Prototype packet: Material catalog

The original mixed packet order is retained as a numbered material catalog,
not a second audience-learning requirement. The audience routes above decide
when to use each source, form, and aid.

1. [Project brief](../../project/game-concept.md#project-brief) — scope, tone, and design boundaries.
2. [Core loop](../../project/game-concept.md#core-game-loop) — what players do during play.
3. [Game master and player roles](roles-and-command.md) — authority, information, and responsibility.
4. [First prototype scenario](scenario.md) — fictional matchup, objectives, and infantry-only limits.
5. [Town map and terrain sectors](map-and-terrain.md) — named sectors, routes, control locations, and information layers.
6. [Control and victory conditions](control-and-victory.md) — the published result test.
7. [Prototype operating procedure](operating-procedure.md) — clock, orders, reports, and continuity.
8. [Timing and action aids](timing.md) — routine movement and action times.
9. [GM setup checklist](../../archive/tabletop/gm/setup-and-readiness.md#setup-checklist) — prepare and start a session.
10. [Initial scenario briefing template](../../archive/tabletop/templates/scenario-briefing.md) — fill and deliver the opening briefings.
11. [Communication and order dry run](../../archive/tabletop/gm/communication-rehearsal.md#dry-run) — verify channels, orders, reports, and freeze/restart handling.
12. [Final GM preflight and readiness checklist](../../archive/tabletop/gm/setup-and-readiness.md#final-preflight) — make the final go/no-go decision.
13. [Prototype combat and contested actions](contact-and-combat.md) — resolve contact without a full combat simulation.
14. [Commander role sheets](../../archive/tabletop/templates/commander-role-sheets.md) — hand one private sheet to each commander.
15. [Prototype roleplay layer](roleplay.md) — create a lightweight commander identity and run safe, bounded roleplay.
16. [Quick reference](../../archive/tabletop/quick-reference.md) — keep visible during play.

### Prototype packet: Required physical or shared materials

- One shared digital Brackenford town-scale map with named sectors and surrounding terrain, prepared from the [authoritative town map specification](map-and-terrain.md).
- One hidden master map and one filtered map or status sheet per side.
- A small number of **force markers** for each company, as defined in the scenario setup. For the first human test, each marker represents one immediate subordinate echelon of the company. The broader hierarchy uses one marker for each immediate subordinate unit at the command level being played.
- Two GM-defined hidden starting zones, asymmetric but balanced, with approved commander-selected force-marker placement and readiness conditions.
- A visible clock, a timer, and a shared order register.
- Printed or shared copies of the GM checklist, commander sheets, order form, timing aid, and report format.
- One Discord server with a group channel for non-sensitive game communication, GM-visible role-based commander/superior/subordinate channels where needed, and a GM-visible path for any approved opposing-side contact.
- A dice or other agreed simple resolution aid for GM adjudication.
- A contact register with response deadlines and outcome records.

### Prototype packet: Packet boundaries

This packet defines the **first human test** as one company vs. one company on one scenario day: 08:00–22:00 active, ending after the Day 1 final control check. The packet retains the seven-day overnight-capable procedures for separate solo/AI rehearsal and future multi-day tests; those procedures are not required to run the first human session. The broader game architecture is hierarchical and may support players at different command echelons, but those additional roles are outside this packet unless explicitly added to a later test scope. It does not add vehicles, air support, artillery, cyberwarfare, national politics, detailed equipment, or software.

### Prototype packet: Before play

The group must prepare the shared digital map from the authoritative ASCII specification, choose its map platform and access controls, configure the Discord server and its GM-visible role-based channels, and confirm the hidden starting zones and readiness conditions and any scenario-specific terrain or weather. Exact calendar dates are not part of the prototype packet. The GM publishes the victory test and the real-life priority rule: real life takes precedence, and the GM may adjust or end play at discretion while preserving the game state. Personal chat is not part of the game record.

Complete the briefing template, run the communication and order dry run, and pass
the final GM preflight before accepting the first operational order.

The [GM route](../../archive/tabletop/gm/index.md#prepare-in-this-order) links the readiness
guide, communication rehearsal, participant briefing, packet manifest, and
preparation tooling. Players start with [Learn to play](../../archive/tabletop/learn/index.md).
