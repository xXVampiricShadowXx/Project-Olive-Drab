# The game code

This folder holds the Olive Drab game code, written in Rust. Right now it
is two pieces:

- The **rules engine** plays today's prototype rules the way a game master
  would. It keeps the true state of the world, runs every timer, opens and
  resolves contacts, and tells each side only what that side could know.
- The **map builder** makes a sector map for the engine from
  OpenStreetMap data. It is how the Sejny map will be made. See
  [Build a map from OpenStreetMap](#build-a-map-from-openstreetmap).

All game logic lives here. The plan is for the future Godot client to
show what the engine says and send orders back, and nothing more, so the
client can change without touching the rules.

The rules themselves are in
[docs/reference/prototype/](../docs/reference/prototype/index.md). The
engine follows them. Where they leave a call to the game master's
judgment, the engine uses a **placeholder formula** that the rule owner
has not decided yet. Those are listed under
[Placeholder formulas](#placeholder-formulas), and every open question is
in one list under [Open questions](#open-questions).

## What's in here

A Rust project is split into **crates**, which are packages of code. This
workspace has three:

```text
Cargo.toml                 the workspace: lists the crates and shared settings
crates/
  sim/                     olive-drab-sim: the rules engine (a library)
    src/
      lib.rs               overview and the rule-to-module table
      world.rs             the running scenario and the loop that advances it
      clock.rs             scenario time ("D1 08:30")
      map.rs               sectors, terrain, links, river crossings, control pairs
      movement.rs          the movement aid: routes and their times
      orders.rs            orders, timed steps and contact instructions
      units.rs             strength, readiness, position, posture
      contact.rs           contact triggers, exchanges, falling back
      observe.rs           what each side sees, and its reports
      control.rs           control pairs and town control
      dice.rs              the d6 and how results compare
      judgment.rs          the placeholder formulas (J2 to J6)
      events.rs            the event log
      scenario.rs          reading a scenario file
    tests/day1.rs          runs the whole Day 1 script
  cli/                     olive-drab: a command-line runner (a program)
  mapgen/                  olive-drab-mapgen: the map builder (a program)
    src/
      lib.rs               overview and the formula-to-module table
      settings.rs          reading a settings file
      geo.rs               latitude and longitude to the UTM grid and MGRS
      osm.rs               reading OpenStreetMap data from an Overpass answer
      cover.rs             ground cover per sector, and terrain (M1)
      river.rs             river edges and crossings (M2, M3)
      design.rs            names, approaches, control pairs (M4 to M6)
      write.rs             writing the map, the report and the preview
    tests/toy_town.rs      builds a made-up town from start to finish
data/
  map/base.toml            the Brackenford test map
  map/sejny/settings.toml  settings for building the Sejny map
  rules/timing.toml        numbers taken from the rules, such as move times
  rules/judgment.toml      numbers for the placeholder formulas
  scenarios/brackenford-day1.toml   the Day 1 engine test script
```

`data/rules/timing.toml` holds only numbers written in the rules.
`data/rules/judgment.toml` holds only placeholder numbers. Changing a
number there changes the game without touching the code.

## Run it

1. Install Rust with [rustup](https://rustup.rs). Version 1.88 or newer
   works.
2. From the repository's top folder, run the Day 1 script:

   ```sh
   cargo run -p olive-drab -- run data/scenarios/brackenford-day1.toml
   ```

   The first run downloads a few libraries and builds the code, so it
   takes a minute. Later runs take a second.

Options go after the scenario file:

| Option | What it does |
|---|---|
| `--side nato` or `--side russia` | Show only what that commander sees. |
| `--seed 7` | Use another seed for the dice. |
| `--json day1.jsonl` | Also write the log as JSON Lines, one event per line, for other tools. |

To run the tests: `cargo test`.

## Read a run

Each log line has a time, who may see it, and what happened:

```text
D1 10:15  master  Contact 1 opened in C3, D3: Market Square is contested. ...
D1 10:15  nato    Contact 1 report: our N1 in contact around C3, D3. Observed: enemy 1 in D3 (suspected). ...
D1 10:15  public  Contact 1, exchange 1: NATO rolled 6, Russia rolled 3: narrow edge for NATO.
```

- **public** lines go to both commanders, such as control changes and the
  dice rolls of a contact.
- **nato** and **russia** lines go to one side, such as its orders, its
  reports and what happens to its units.
- **master** lines are the game master's record, such as how the band was
  chosen.

A side's reports never name enemy units. Each side labels the enemy units
it has seen "enemy 1", "enemy 2" and so on, in the order it first saw
them.

The same scenario and seed always give the same day, roll for roll. That
makes any run repeatable: to show someone a strange result, give them the
scenario and the seed.

The Day 1 script is a test fixture for the code, not a designed scenario.
It exists so the engine can run a whole day from 08:00 to 22:00. The rule
owner may replace it.

## How the engine works

- A **scenario file** names the map, the rule numbers, the sides, the
  units, the weather windows, and a script of orders, each with the time
  it arrives. See [Write a scenario](#write-a-scenario).
- The engine keeps a list of **scheduled moments**: an order arriving, a
  unit entering a sector, a response window closing. It jumps from one
  moment to the next instead of ticking through empty minutes. Every
  duration in the rules is a whole number of minutes, so nothing is lost.
- Once everything due at a minute has happened, the engine checks for
  **contact**, updates what each side **sees**, and recomputes
  **control**.
- At the end time it makes the final control check and the run stops.

## Write a scenario

A scenario is a TOML text file. The
[Day 1 script](../data/scenarios/brackenford-day1.toml) is a commented
example. Paths in it are relative to the file. It has:

- `name`, `map`, `timing`, `judgment`, `start`, `end` and `seed`;
- a `[sides.nato]` and a `[sides.russia]` table, each with a `name` and a
  starting `zone`;
- one `[[units]]` table per unit: `id`, `name`, `side` and `sector`, and
  optionally a starting `strength`, `readiness` and `preparation`;
- optional `[[conditions]]`: `kind` (`poor_visibility` or `heavy_rain`),
  `from` and `until`;
- `[[orders]]`, each arriving at its time as if the commander sent it
  then. A new order replaces the unit's last one.

| Order field | Meaning |
|---|---|
| `at` | When the order arrives, such as `"12:00"`. |
| `unit` | The unit's id. |
| `action` | `move`, `prepare`, `observe` or `hold`. |
| `to`, `route` | For a move: where to, and every sector entered on the way. Without a route, the engine takes the fastest one. |
| `unknown_route` | `true` adds the 30 minutes for an unknown route. |
| `at_least_minutes` | A slower, deliberate move that takes at least this long. |
| `sector` | For `observe`: the neighboring sector to watch. |
| `on_arrival` | `hold` or `prepare` once the move ends. |
| `on_contact` | The standing instruction: a `response` (`hold`, `probe`, `attack`, `prepare`, `reserve`, `commit` or `withdraw`), and optionally `withdraw_at`, a strength such as `"depleted"`, and `withdraw_to`, a sector. |
| `purpose` | The commander's intent, in words. |
| `id` | Optional. Without it, orders are numbered per unit: `N1-1`, `N1-2`. |

## Build a map from OpenStreetMap

The map builder turns [OpenStreetMap](https://www.openstreetmap.org) data
into a map in the same format as [data/map/base.toml](../data/map/base.toml).
It reads a **settings file**: where the grid lies, which date's data to
use, the numbers of the [map formulas](#map-formulas), and the rule
owner's own choices. [data/map/sejny/settings.toml](../data/map/sejny/settings.toml)
is the commented example, for Sejny.

It works in two steps, so the download happens only once.

1. Fetch the data. This needs internet access to the Overpass API
   (overpass-api.de), a free service for OpenStreetMap data, and curl,
   which comes with Windows 10 and later, macOS and most Linux systems.

   ```sh
   cargo run -p olive-drab-mapgen -- fetch data/map/sejny/settings.toml target/sejny/osm.json
   ```

   The settings name a moment in time, so every fetch gets the data as it
   stood then, even after people edit OpenStreetMap.

   The Overpass API is free and often busy. As its rules ask, the fetch
   sends the program's own name, `olive-drab-mapgen`, and when the server
   is busy it waits and tries again, longer each time, for about 4
   minutes. If it still fails, try again later.

2. Build the map from the saved data:

   ```sh
   cargo run -p olive-drab-mapgen -- build data/map/sejny/settings.toml target/sejny/osm.json
   ```

   This writes three files next to the settings file, in
   `data/map/sejny/`:

   - `map.toml`, the map, for a scenario's `map` line;
   - `report.md`, how each result was reached, sector by sector, and
     anything worth checking;
   - `preview.svg`, a picture of the map that opens in a web browser.

   To write them somewhere else, add `--out` and a folder.

To set a result yourself, such as a sector's name or where the river can
be crossed, add it under `[choices]` in the settings file and build again.
A choice replaces that formula's result, and the report marks it as
chosen. To see the Overpass query without sending it, run `query` with the
settings file.

A built map lists its river as `river_edges`: every pair of neighboring
sectors the river runs between, such as `"C3-D3"`. A real river winds, so
it rarely follows one line between two rows, as `river_boundary` does in
the Brackenford map. The engine reads either.

The built `map.toml` and `report.md` are OpenStreetMap data, so they are
under the [Open Database License](https://opendatacommons.org/licenses/odbl/1-0/)
(ODbL), not CC BY-SA, and each one says so at its top. The preview is a
picture, under CC BY-SA 4.0 with the OpenStreetMap credit.
[LICENSING.md](../LICENSING.md) explains. Commit all three with the
settings file. Leave the fetched answer in `target/`, which git ignores:
it is large, and the same snapshot can be fetched again.

## Where each rule lives

| Rule page | Code |
|---|---|
| [Timing](../docs/reference/prototype/timing.md): the scenario clock, the movement aid, action times, conditions | [clock.rs](sim/src/clock.rs), [movement.rs](sim/src/movement.rs), [world.rs](sim/src/world.rs) |
| [Map and terrain](../docs/reference/prototype/map-and-terrain.md): sectors, terrain, the river, control pairs | [map.rs](sim/src/map.rs) |
| [Contact and combat](../docs/reference/prototype/contact-and-combat.md): triggers, response windows, the resolution sequence, consequences, reports | [contact.rs](sim/src/contact.rs), [observe.rs](sim/src/observe.rs), [dice.rs](sim/src/dice.rs), [judgment.rs](sim/src/judgment.rs) |
| [Control and victory](../docs/reference/prototype/control-and-victory.md): control pairs, town control, the result | [control.rs](sim/src/control.rs), [world.rs](sim/src/world.rs) |
| [Scenario](../docs/reference/prototype/scenario.md): sides, units, starting zones | [scenario.rs](sim/src/scenario.rs), [brackenford-day1.toml](../data/scenarios/brackenford-day1.toml) |

## Placeholder formulas

The prototype rules leave these calls to the game master. A program has
no game master, so each call needs a formula. None of these has been
decided. Each was proposed with the first rules-engine pull request, for
the rule owner to accept, change or replace.

| | The call | Placeholder formula |
|---|---|---|
| J1 | When a sighting becomes a contact | A contact opens when opposing units are in the same sector (close contact, 15-minute window); when a unit sets off into a sector holding an enemy and its side has a report of an enemy there at "reported" or better (routine, 30 minutes); or when opposing units are both inside one control pair (routine). Anything else is only a report. Broken units never start or keep a contact. |
| J2 | How sure a sighting is, and when it goes stale | Tables by the terrain the enemy is in, one for ordinary watching and one for an Observe order. Units in built-up ground see only their own sector unless ordered to observe. A moving enemy is one step easier to see; poor visibility makes every sighting one step less sure. A report loses one step of confidence every 30 minutes. When the sides meet in one sector, a side whose reports showed none of the enemy there or next door is caught by surprise. |
| J3 | The uncertainty band | Each side counts only its single clearest advantage: decisive numbers (twice the enemy's strength points or more) 3, a fortified position 3, clear numbers (one and a half times) 2, a ready position 2, surprise 2, cover 1, steadier troops 1. Positions and cover count only while holding against an enemy that presses. The heavier advantage gets the favorable band and the other side the unfavorable one; equal weights stay even. Strength points: fresh 3, pressured 2, depleted 1, broken 0. |
| J4 | The consequences of an exchange | A table by each unit's response and its result, in [judgment.rs](sim/src/judgment.rs). The time cost is 15 minutes, the lowest the rules allow. |
| J5 | The response when a deadline passes with no instruction | Withdraw if the unit is depleted or worse, or shaken and outnumbered. Otherwise hold. Silence is never an attack. |
| J6 | The safest sector to fall back to | A neighboring sector the unit can enter, outside the contact and away from every known enemy, nearest the side's starting zone by movement time. Ties go to the first sector in alphabetical order. |

The numbers are in [data/rules/judgment.toml](../data/rules/judgment.toml)
and the logic is in [judgment.rs](sim/src/judgment.rs) (J1 is in
[contact.rs](sim/src/contact.rs)).

### Map formulas

Building a map from real data takes calls of the same kind: what counts
as woods, where a winding river meets the grid, what to call a sector.
None of these has been decided either. The numbers are in the settings
file, and the rule owner can replace any result under `[choices]`.

| | The call | Placeholder formula |
|---|---|---|
| M1 | Each sector's terrain | Ground cover is measured every 5 m. A sector gets every label whose threshold it passes, then takes the most restrictive one, as the map rules say for a sector with more than one: built (built-up land on 40% of its land, or buildings on 10%), then woods (trees on 50%), then broken (trees and rough ground such as scrub, orchards or wetland on 40% together), then road (400 m of main road), then open. |
| M2 | Where the river runs between sectors | Two neighboring sectors are on opposite banks when the straight line between their centres crosses the river an odd number of times. The edge between them is then a river edge. |
| M3 | Where the river can be crossed | Every road or path that crosses the river, bridge or ford, makes the river edge it falls on a crossing. |
| M4 | Sector names | The first kind of named feature in the sector: a square; a neighbourhood, village or other named place; a lake, hill, wood or park; or else the street that runs longest through it. A sector with none is named by its terrain, such as "Fields H8". Names are OpenStreetMap's, in the local language. Places of worship, memorials, cemeteries, schools and hospitals are never used. |
| M5 | Approaches | One per map edge. It enters through the edge sectors that main roads leave by, and is named after the most important of those roads. An edge with no main road is entered anywhere along it. |
| M6 | Control pairs and objectives | The town centre pair is the sector with the town's point on the map and its most built-up neighbor on the same bank. The town hall pair is the sector with the town hall and its most built-up neighbor on the same bank, outside the first pair. Both are objectives. |

The logic is in [crates/mapgen](mapgen/src/lib.rs), one module per
formula.

## Open questions

Each item says what the engine does now. All of them are for the rule
owner to decide.

**The placeholder formulas**

1. Are J1 to J6 above a good starting point? Any of them can change.
2. Two units that both hold in a contested control pair keep exchanging
   every 30 minutes for as long as they stay. In the Day 1 script, the
   Town Hall Quarter standoff runs 14 exchanges from 10:15 to 16:45, and
   none of them changes anything. Should a standoff where nobody presses
   stop exchanging until someone does?
3. Both sides can be caught by surprise in the same meeting. Then neither
   gets the advantage. Is that right?
4. Nothing brings readiness back yet, because there is no Reorganize
   action. A shaken unit stays shaken all day. What should restore it?
5. A withdrawal is clean if the enemy is not pressing or the exchange was
   won or equal; pressured on a narrow loss (readiness drops, or 15
   minutes if already shaken); and fails on a clear loss (the unit loses
   strength and stays). The rules' other choice for a pressured
   withdrawal, giving ground one more sector, is not used. Is that the
   right split?

**How the engine reads the rules**

6. The river can be crossed only at the named crossings, and a crossing
   takes the slower of 60 minutes and the far sector's own time.
7. One condition adjustment, the largest active when an order starts,
   applies to the whole order, even if the weather changes partway. A
   move's extra minutes go on its last leg.
8. A unit is always in exactly one sector. It stays in the old sector
   until a leg's full time has passed.
9. A finished order stays in force as the unit's position order, so its
   contact instruction keeps applying until a new order replaces it.
10. A new order for a unit in contact waits until the contact ends, but
    its contact instruction applies at once.
11. A unit that joins a running contact gets that contact's next
    deadline, not a fresh response window.
12. Everything due at the same minute happens together, before contact
    is checked. The day ends at the end time exactly: a move finishing at
    22:00 does not count.
13. Giving ground or withdrawing moves the unit at once, and the move's
    time follows as time the unit is busy. Time still owed carries over
    to a new order. With nowhere safe to give ground, the unit loses one
    strength step instead.
14. A unit that gave ground keeps its instruction but stops pressing:
    Attack, Commit and Probe become Hold. A withdrawing unit's instruction
    becomes Withdraw.
15. When a contact ends, each paused order resumes, unless its next leg
    leads into a sector with a reported enemy and the unit was not
    attacking. Then the order closes and the unit holds.
16. A probe takes the place of the unit's move: after the exchange, the
    move order closes.
17. A unit told to stay in reserve stays out of the exchange while other
    units of its side are committed.
18. Dice rolls and the result are shown to both sides. The band and its
    reasons are the game master's alone. A contact report shows each enemy
    unit at "suspected" or better.

**The Sejny map**

19. The grid is 8 by 8 sectors of 500 m, so 4 by 4 km around the town.
    With the timing aid's 30 minutes to enter an open sector, that is
    about 1 km an hour on open ground. Is that the right size and scale?
20. Are the M1 thresholds right? For example, a sector counts as built
    when buildings cover a tenth of its land.
21. The engine lets units cross a river only at its crossings. Should
    every other stretch of the Marycha be impassable, or only slow? And
    should footbridges and paths count as crossings, or only roads?
22. The rules have no water terrain. A sector that is mostly lake takes
    the terrain of its land, and units can walk into it. Should water be
    impassable? That needs an engine change.
23. Names come from OpenStreetMap, in Polish. Keep them, or use English?
24. M4 and M6 never use places of worship, memorials, cemeteries, schools
    or hospitals, so Sejny's basilica and the White Synagogue can be
    neither a sector's name nor an objective. Is that the right line?
25. M6 makes two control pairs, the town centre and the town hall, which
    are also the only objectives. Brackenford also has two approach
    objectives. Should Sejny have some, and where?
26. Where does each side start? Starting zones belong to the scenario,
    not the map. Lithuania lies east of Sejny and Belarus to the
    south-east.
27. The data is taken as it stood on 1 December 2026. Is that date right?

## Not built yet

- **The Sejny map itself.** The [map builder](#build-a-map-from-openstreetmap)
  is ready, but the cloud environment it was written in cannot reach the
  Overpass API.
- Leaving the map by a formal withdrawal, secondary conditions,
  reorganizing, holding to win, night as a condition, and standing orders
  richer than one response.
- A simple viewer for development (Bevy), the server, and the Godot
  client.

## Before a pull request

Run these from the repository's top folder. The same checks run on every
pull request.

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

The code is under the AGPL, version 3 or later. See
[LICENSING.md](../LICENSING.md).
