# The game code

This folder holds the Olive Drab game code, written in Rust. Right now it
is three pieces:

- The **rules engine** plays today's prototype rules the way a game master
  would. It keeps the true state of the world, runs every timer, opens and
  resolves contacts, and tells each side only what that side could know.
- The **terrain format** stores a real place's map: the height of the
  ground and of whatever stands on it, the land cover every 5 m, and every
  building, road, river and bridge. It answers questions about the
  ground at any MGRS grid reference: see [Ask the map](#ask-the-map). The
  engine will move units over it.
- The **map builder** makes a terrain map of a real place from open data.
  It made the Sejny map. See [Build a terrain map](#build-a-terrain-map).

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
workspace has four:

```text
Cargo.toml                 the workspace: lists the crates and shared settings
crates/
  sim/                     olive-drab-sim: the rules engine (a library)
    src/
      lib.rs               overview and the rule-to-module table
      world.rs             the running scenario and the loop that advances it
      clock.rs             scenario time, in seconds ("D1 08:30", "D1 08:30:15")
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
  cli/                     olive-drab: runs scenarios and asks the map (a program)
  terrain/                 olive-drab-terrain: the terrain format (a library)
    src/
      lib.rs               the package's files, and loading and checking them
      raster.rs            the height and cover grids, stored as PNG images
      cover.rs             the land cover classes
      features.rs          buildings, roads, water, bridges and the rest
      sites.rs             objectives and protected sites
      geo.rs               latitude and longitude, the UTM grid and MGRS
      query.rs             what is at a point, what lies between two, line of sight
    tests/sejny.rs         loads the committed Sejny map and asks it questions
  mapgen/                  olive-drab-mapgen: the map builder (a program)
    src/
      lib.rs               overview, the build, and buildings' heights (T1)
      settings.rs          reading a settings file
      topo.rs              the topographic database: cover, buildings, roads, water
      shp.rs               reading its shapefiles
      elevation.rs         the terrain and surface models
      asc.rs               reading their tiles
      osm.rs               reading OpenStreetMap data from an Overpass answer
      sites.rs             objectives and protected sites (T2 to T4)
      geom.rs              points, lines and areas
      report.rs            the report
      preview.rs           the preview picture
data/
  map/base.toml            the Brackenford test map
  map/sejny/               the Sejny terrain map, its settings, report and preview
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

## Ask the map

Two commands answer questions about the Sejny map's ground. Give places
as MGRS grid references. Inside one map the zone and band can be left
out, so `FE 5374 9773` is the same as `34U FE 5374 9773`, and no quotes
are needed. A reference with fewer digits names a bigger square, and the
question is asked at its middle: 4 digits each way name a 10 m square,
5 digits a 1 m square.

**What is at a point:**

```sh
cargo run -p olive-drab -- at FE 5374 9773
```

```text
34U FE 53745 97735, the middle of the 10 m square 34U FE 5374 9773
on the Sejny map, at 54.10477° N, 23.35159° E

Ground    135.4 m above sea level, sloping 3.2% down to the W
Cover     building
Standing  9.0 m high: a building
Building  office building, 2 storeys, 10.7 m high (measured)
Nearby    11 m N      track, paved, 4.0 m wide
          23 m W      main road 653 "Józefa Piłsudskiego", paved, 8.3 m wide
Sites     here        Starostwo Powiatowe w Sejnach (county office), primary objective
          36 m NW     Pomnik Powstania Sejneńskiego (monument), protected site
          ...
Place     788 m NW    Sejny (town)
```

It gives the ground's height and slope, the land cover, how high trees
or a roof stand there, the building or named lake it is in, the roads,
water, barriers and landmarks within 25 m, the objectives and protected
sites within 250 m (or the nearest one), and the nearest town or
village.

**What lies between two points, and whether one sees the other:**

```sh
cargo run -p olive-drab -- between FE 5281 9574 to FE 5374 9773
```

It gives the straight line's length and grid bearing, in degrees and
NATO mils (6400 to the circle); how much it climbs and falls, and its
highest and lowest points; the land cover along it; every road,
watercourse, bridge, barrier and power line it crosses, and every
building and named lake it enters; and the line of sight from the first
point to the second.

The line of sight runs from an eye 1.7 m above the ground at the first
point, a standing person, to a point 1.7 m above the ground at the
second. `--eye` and `--target` change those heights, such as
`--eye 12` for a lookout on a roof. The ground, trees and buildings
block it, and so does anything else the surface model shows standing in
the way. It allows for the curve of the earth, and for the air bending
the line of sight back down a little (the usual refraction coefficient,
0.13). Nothing within one 5 m cell of either end blocks it, and neither
does a building either end is in: a unit in a building looks out of its
windows. The answer says the lowest height at the far end that the eye
sees, and what limits it: a crest, a roof or a treetop.

These are facts about the ground. What a unit actually makes out, such
as a glimpse of a vehicle through the edge of a wood, is a rule, and
comes with sight and contact on the map.

Both commands read `data/map/sejny` from the repository's top folder.
To read another terrain package, add `--map` and its folder.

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
  unit entering a sector, a response window closing. Its clock counts
  seconds, and it jumps from one moment to the next instead of ticking
  through the time in between. Every duration in today's rules is a whole
  number of minutes, so for now everything happens on a whole minute, and
  the log shows seconds only when a moment falls between them.
- Once everything due at a moment has happened, the engine checks for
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

## Build a terrain map

The map builder makes a **terrain package**: one folder that holds a real
place's map for the engine, in six files.

| File | What it holds |
|---|---|
| `terrain.toml` | Where the map lies on the UTM grid, how it was built, and its sources. |
| `ground.png` | The height of the ground above sea level, every 5 m. |
| `surface.png` | The height of whatever stands on the ground, such as trees and roofs, every 5 m. |
| `cover.png` | The land cover every 5 m, such as open, woods, built-up or lake, and where the ground is wet. |
| `features.json` | Every building, road, path, watercourse, bridge, ford, hedge, wall, power line, landmark and place name, to the decimetre. |
| `sites.toml` | The objectives and protected sites, each with its tier and MGRS grid reference. |

The engine and the builder share one definition of these files, in
[crates/terrain](terrain/src/lib.rs), and a test loads the committed
Sejny map on every change, so neither can drift from the other.

`sites.toml` is the rule owner's to edit: change a tier, remove a site, or
add one with a grid reference read off the preview. The builder writes it
only when the folder has none, so a rebuild keeps those edits.

The builder reads a **settings file**.
[data/map/sejny/settings.toml](../data/map/sejny/settings.toml) is the
commented example. It gives the map's square on the UTM grid, and where to
download each source:

- **BDOT10k**, Poland's 1:10,000 topographic database, for the land cover,
  buildings, roads, water, bridges and the rest;
- **NMT and NMPT**, Poland's terrain and surface models from airborne laser
  scanning, for the heights;
- **OpenStreetMap**, for the objectives and protected sites, and the
  footbridges and fords the topographic database leaves out.

It works in two steps, so the download happens only once.

1. Fetch the data into a folder. This needs internet access and curl,
   which comes with Windows 10 and later, macOS and most Linux systems.

   ```sh
   cargo run -p olive-drab-mapgen -- fetch data/map/sejny/settings.toml target/sejny
   ```

   It downloads about 250 MB, which unpacks to about 900 MB, and takes
   up to an hour, mostly for the height models, which Poland's geoportal
   sends in 128 tiles. Files already there are kept, so if a download
   fails, run the same command again later. As the servers' rules ask, the
   fetch names itself, `olive-drab-mapgen`.

   The OpenStreetMap data is taken as it stood on the date in the
   settings, so every fetch gets the same. The topographic database is
   updated a few times a year, so a later fetch can differ a little.

2. Build the map:

   ```sh
   cargo run --release -p olive-drab-mapgen -- build data/map/sejny/settings.toml target/sejny
   ```

   It takes about 15 seconds and writes, next to the settings file:

   - the package, and `sites.toml` if there is none yet;
   - `report.md`: the sources, the ground, the land cover, every kind of
     feature, and the sites with their grid references;
   - `preview.svg`: a picture of the map that opens in a web browser, with
     the 1 km grid, the sites numbered as in the report, and an inset of
     the town at twice the scale.

   To write them somewhere else, add `--out` and a folder. To see the
   OpenStreetMap query without sending it, run `query` with the settings
   file.

The package and the report hold OpenStreetMap data, so they are under the
[Open Database License](https://opendatacommons.org/licenses/odbl/1-0/)
(ODbL), not CC BY-SA. The preview is a picture, under CC BY-SA 4.0 with
the OpenStreetMap credit. [LICENSING.md](../LICENSING.md) explains.
Commit them all with the settings file. Leave the downloads in `target/`,
which git ignores: they are large, and can be fetched again.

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

### Map placeholders

Building a map from real data takes calls of the same kind: how tall a
building is when the height model misses it, and which places matter
most. None of these has been decided either. The rule owner can change any
site's tier in `sites.toml`, which the builder then keeps.

| | The call | Placeholder |
|---|---|---|
| T1 | A building's height | The highest reading of the surface model inside the building, if it stands at least 2.5 m above the ground. Otherwise 3 m for each floor the topographic database gives, plus 1.5 m for the roof. |
| T2 | The tier of each kind of site | Primary: county, town and commune offices, the county police and fire service headquarters, the 110 kV substation, bridges on main roads, and road bridges over a river on secondary and tertiary roads. Secondary: road bridges over a river on lesser roads, masts, fuel stations, the post office and the roads authority. Tertiary: volunteer fire stations, footbridges over a river, and fords. Protected, marked but never objectives: hospitals, places of worship, schools, kindergartens, museums, cemeteries, memorials, monuments, monasteries and historic buildings. Sites of one tier within 60 m of each other are one site. |
| T3 | High ground | The 8 hills that rise most above the lowest ground joining them to higher ground, if they rise at least 15 m, are tertiary objectives. |
| T4 | Road junctions | Where a national or voivodeship road meets another national, voivodeship or county road: secondary when two national or voivodeship roads meet, otherwise tertiary. Meeting points within 150 m are one junction. |

The logic is in [crates/mapgen](mapgen/src/lib.rs): T1 in
[lib.rs](mapgen/src/lib.rs), T2 to T4 in [sites.rs](mapgen/src/sites.rs).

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
12. Everything due at the same moment happens together, before contact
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

The rule owner answered the first questions about the Sejny map on
4 December 2026, and the map follows those answers: a 10 by 10 km square,
Polish names, the data as it stood on 1 December 2026, protected sites
marked, and objectives in tiers that NATO holds at the start. Units will
move freely, located by real MGRS grid references, at speeds set by their
own stats, the ground and what stands on it. The map already answers
questions at any grid reference (see [Ask the map](#ask-the-map)). The
next step teaches the engine to move units over it, together with these
crossing rules: footbridges and paths carry infantry but not vehicles,
the river can be crossed away from a crossing with a boat or a
river-crossing vehicle, and lakes only by amphibious and naval units. Russia attacks from the south-east; NATO's
reinforcements and its way out run east into Lithuania or west, deeper
into Poland.

19. Are T1 to T4 a good starting point? Any tier can be changed in
    `sites.toml`.
20. T2 makes every road bridge over the Marycha on a secondary or
    tertiary road primary, so the bridge on road 651 north-west of the
    town is primary, like the three in the town and the one on DK16 south
    of it.
21. The map holds 8 hills (T3) and 9 road junctions (T4) as tertiary and
    secondary objectives. Are those worth holding, or should some go?

## Not built yet

- **Moving on the Sejny map.** The engine still plays on the Brackenford
  sector map. Its clock counts seconds, and the Sejny map answers
  questions at any grid reference, but units, orders and reports do not
  use the map yet. Movement over the terrain is the next step, then sight
  and contact on it.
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
