# The game code

This folder holds the Olive Drab game code, written in Rust. Right now it
is four pieces:

- The **rules engine** plays today's prototype rules the way a game master
  would. It keeps the true state of the world, runs every timer, opens and
  resolves contacts, and tells each side only what that side could know.
  On a real terrain map it moves units freely, located by MGRS grid
  reference, and they see and fight each other, for objectives, through
  a whole day: see [Move on the map](#move-on-the-map),
  [See and fight on the map](#see-and-fight-on-the-map) and
  [A day on the map](#a-day-on-the-map).
- The **world server** runs a world for its players over the network,
  each in a seat on one side, and tells each side's players what their
  side knows of it, and nothing else, in the messages of a versioned
  protocol: see [Serve a world](#serve-a-world) and
  [What a side may know](#what-a-side-may-know).
- The **terrain format** stores a real place's map: the height of the
  ground and of whatever stands on it, the land cover every 5 m, and every
  building, road, river and bridge. It answers questions about the
  ground at any MGRS grid reference: see [Ask the map](#ask-the-map).
- The **map builder** makes a terrain map of a real place from open data.
  It made the Sejny map. See [Build a terrain map](#build-a-terrain-map).

All game logic lives here. The Godot desktop client shows what the
engine says and sends orders back, and nothing more, so the client can
change without touching the rules.

The rules themselves are in
[docs/reference/prototype/](../docs/reference/prototype/index.md). The
engine follows them. Where they leave a call to the game master's
judgment, the engine uses a **placeholder formula** that the rule owner
has not decided yet. Those are listed under
[Placeholder formulas](#placeholder-formulas), and every open question is
in one list under [Open questions](#open-questions).

## What's in here

A Rust project is split into **crates**, which are packages of code. This
workspace has six:

```text
Cargo.toml                 the workspace: lists the crates and shared settings
client/                    the Godot desktop client, which has its own guide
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
      field/               free movement on a terrain map
        mod.rs             overview and the rule-to-module table
        stats.rs           the unit and terrain stats (S1 to S13)
        light.rs           day and night from the real sun (L1)
        costmap.rs         the 5 m cost map and the crossing rules
        route.rs           finding a route, and how long it takes
        sight.rs           who sees whom (J2 on the map)
        picture.rs         each side's reports and picture of the enemy
        contact.rs         contacts and exchanges (J1)
        retreat.rs         where a unit falls back to, and why it finds nowhere (J6)
        resume.rs          what becomes of a move that a contact held up
        control.rs         objectives, who holds them, and the result (C1 to C5)
        recovery.rs        readiness and strength coming back out of contact (S13)
        situation.rs       a side's open contacts, and what its units wait to do
        preview.rs         what an order would do, before it is given
        summary.rs         how a world went for a side, once it has ended
        scenario.rs        reading a scenario on a terrain map, and the ways on and off it
        world.rs           orders, moving units, coming and going, and looking about
        log.rs             the event log, and who may see each entry
        plain.rs           the log in plain words, for a side's commander
        journal.rs         a world's journal: its orders and checks, and playing it again
        stuck.rs           whether anything in a world is stuck: a check on the engine
    tests/day1.rs          runs the whole Day 1 script
    tests/sejny_movement.rs  runs the Sejny movement script
    tests/sejny_contact.rs   runs the Sejny contact script
    tests/sejny_day.rs     runs the Sejny day
    tests/sejny_week.rs    runs the Sejny week, never stuck, and resumes it from its journal
  server/                  olive-drab-server: the world server, and the protocol (a library)
    src/
      lib.rs               overview
      protocol.rs          the messages between the server and a client, and their version
      view.rs              each side's view of a world, and the snapshots and updates of it
      folder.rs            a world's folder: making it, its journal, and catching it up
      seats.rs             seats, invite codes and tokens
      serve.rs             the server: its connections, and the world's thread
      client.rs            a connection to a server, as a client makes it
      bot.rs               a bot that plays a seat
    tests/fog.rs           leak tests: a seat gets nothing its side may not know
    tests/network.rs       joining, seats and orders over the network
    tests/gate.rs          two bots play the Sejny day over the network, and learn nothing they may not
  cli/                     olive-drab: runs scenarios, asks the map, finds routes (a program)
    build.rs               builds the replay viewer for WebAssembly
    src/
      main.rs              the command line
      ground.rs            at and between
      field.rs             runs on a terrain map, and route
      live.rs              worlds that run live: world new, run and show
      host.rs              serving a world: world serve, invite and seats
      solo.rs              a world for one player, as the desktop client runs it: solo
      join.rs              joining a served world, from the console or with a bot
      replay.rs            the replay page: the map, the run's data and the viewer
      replay.html          the page's layout and look, and the loader that starts the viewer
      client_map.rs        the desktop client's map files: client-map
  viewer/                  olive-drab-viewer: the replay viewer, built for WebAssembly (a library)
    src/
      lib.rs               overview, and how the page and the viewer talk
      json.rs              reading the run's data
      data.rs              the run's data, as the viewer holds it
      app.rs               the moment shown, playback, the view and the controls
      page.rs              what the page holds: units, ways, sites and the log
      draw.rs              drawing each moment
      ops.rs               the changes the viewer sends the page
      text.rs              numbers and times as the page writes them
      web.rs               the WebAssembly imports and exports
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
  rules/stats.toml         unit and terrain stats for moving on a terrain map
  scenarios/brackenford-day1.toml   the Day 1 engine test script
  scenarios/sejny-movement.toml     the Sejny movement test script
  scenarios/sejny-contact.toml      the Sejny sight and contact test script
  scenarios/sejny-day.toml          the Sejny day: a whole scripted day on the Sejny map
  scenarios/sejny-week.toml         the Sejny week: seven scripted days and nights on the Sejny map
```

`data/rules/timing.toml` holds only numbers written in the rules.
`data/rules/judgment.toml` and `data/rules/stats.toml` hold only
placeholder numbers. Changing a number there changes the game without
touching the code.

## Run it

1. Install Rust with [rustup](https://rustup.rs). Version 1.89 or newer
   works. The replay viewer is built for WebAssembly, so the first build
   here also adds the `wasm32-unknown-unknown` target, as the
   repository's `rust-toolchain.toml` asks.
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
| `--replay replay.html` | For a scenario on a terrain map: also write a web page that plays the run back on the map. See [Move on the map](#move-on-the-map), [See and fight on the map](#see-and-fight-on-the-map), [A day on the map](#a-day-on-the-map) and [A week on the map](#a-week-on-the-map). |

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

## Move on the map

On a terrain map, units stand anywhere, located by grid reference, and
move continuously over the real ground.

**Watch a run.** The Sejny movement script is an engine test that sends
eight units around Sejny for a morning: infantry on foot and with boats,
trucks, tanks, amphibious carriers and a patrol boat. They pass each
other unseen, since the script turns sight and contact off to test
movement alone. Run it and write its replay with:

```sh
cargo run --release -p olive-drab -- run data/scenarios/sejny-movement.toml --replay sejny-replay.html
```

`--release` builds the fast version of the program, which takes a minute
the first time. The run itself takes about two seconds. It prints the
log and where each unit ended, and writes `sejny-replay.html`, a web page
that opens in any browser with no internet connection.

The replay plays the run back on the map. Press play, or drag the yellow
marker along the timeline, to see every unit where it was at that
second, with the trail of where it has been and the dashed line of where
its order takes it. Hatched stretches of the timeline are the weather.
Click a unit to follow it, or a log line to jump to its moment. Drag to
pan and scroll or pinch to zoom; the corner shows the grid reference
under the pointer. With `--side nato` or `--side russia`, the replay
holds only what that commander sees.

**Ask for a route.** `route` finds the way a type of unit would take
between two points, and how long it takes:

```sh
cargo run --release -p olive-drab -- route FE 5370 9770 to FE 5359 9834
```

```text
An infantry platoon on foot (infantry) from FE 5370 9770 to FE 5359 9834, in clear weather, on the Sejny map:
760 m in 13 min 12 s, 3 km/h on average.

Crossings:
  after 8 min 48 s  at FE 5349 9818: crossed the Marycha by the bridge on Wileńska

The way, stretch by stretch:
  After        From          Going                     Distance  Takes
  0 s          FE 5370 9770  across paved ground       70 m      1 min 07 s
  1 min 07 s   FE 5370 9777  on road 653               320 m     5 min
  6 min 07 s   FE 5350 9802  on Józefa Piłsudskiego    110 m     1 min 41 s
  7 min 48 s   FE 5348 9812  on Wileńska               60 m      1 min
  8 min 48 s   FE 5349 9818  over a bridge             10 m      5 s
  8 min 53 s   FE 5350 9819  on Wileńska               150 m     2 min 50 s
  11 min 42 s  FE 5356 9833  across yards and gardens  40 m      1 min 29 s
```

| Option | What it does |
|---|---|
| `--as truck` | The type of unit, from the stats file: `infantry` (the default), `infantry-with-boats`, `truck`, `wheeled-carrier`, `tracked-carrier`, `tank` or `patrol-boat`. |
| `--via FE 5460 9367` | Pass this point on the way. Give it more than once to pass several, in order. |
| `--weather heavy_rain` | Move in heavy rain, or in poor visibility with `poor_visibility`. |
| `--map DIR`, `--stats FILE` | Use another terrain map or another stats file. |

**How a unit moves:**

- Its speed comes from its type's stats: a speed on each kind of road,
  and off the roads on each kind of land cover, slowed by the slope, by
  ditches, streams and barriers, and by the weather. The numbers are
  placeholders, S1 to S6 under
  [Movement placeholders](#movement-placeholders).
- The engine keeps a cost map with a cell every 5 m and finds routes on
  it the way a navigation app does: the quickest chain of cells, then
  straightened into a natural line. Players never see the cells, and
  units stand and stop anywhere.
- The rule owner's crossing rules hold. A road bridge carries everyone,
  and a footbridge or a path carries people on foot only. Away from a
  bridge, a river can be crossed only by a boat or a river-crossing
  vehicle, and a lake only by amphibious and naval units. A ford carries
  every ground unit. Ditches and streams only slow units down.
- An order sends a unit to a grid reference, passing any `via` points in
  turn. A new order stops a moving unit where it is and starts from
  there. A unit sent where it cannot stand, such as a truck into a
  building, goes to the nearest place it can. Sent where it cannot get,
  it goes as near as it can and the log says how far short it stopped.
- For each move the log gives its length and time, when the unit will
  arrive, the ground it mostly covers and each river or lake it crosses.
  Each crossing and each arrival is logged to the second.

## See and fight on the map

On a terrain map, units see each other from a distance over the real
ground, and fight by the contact procedure of the
[prototype rules](../docs/reference/prototype/contact-and-combat.md):
response windows, standing instructions, the band, one die a side and
graduated consequences, as on the sector map. What those read off the
ground comes from where the units really are. Three calls are made
afresh for the map, and are placeholders like the rest: who sees whom
(J2), when a contact starts (J1) and where a unit falls back to (J6). See
[Sight and contact placeholders](#sight-and-contact-placeholders).

**Watch a run.** The Sejny contact script is an engine test: a Russian
forward detachment comes up from the south-east, over the DK16 bridge and
north along road 663, into a NATO company team holding the south of
Sejny, and fog comes down at 09:15. Run it and write its replay with:

```sh
cargo run --release -p olive-drab -- run data/scenarios/sejny-contact.toml --replay sejny-contact.html
```

With seed 7, the NATO tanks on the open hill west of the valley see the
Russian tanks on road 663 1.1 km away and open fire. The Russian tanks
beat them back twice, the second time into cover among buildings. The
Russian carriers run into the NATO screen in the woods at 60 m, and both
sides are taken by surprise. The screen withdraws to the place by the
police headquarters that its instruction names. In the fog, the Russian
infantry walks into the screen there, neither seeing the other first,
and breaks it. Then it walks into the NATO infantry in the police
headquarters, which sees it coming: caught by surprise, it falls back
the way it came, and NATO holds every primary objective.
`--seed 8` plays the same morning with other dice.

The log says who saw whom, and why. Master lines give each sighting with
its reasons. Each side gets only its own units' reports, with a grid
reference as precise as the sighting is sure:

```text
D1 08:10  master  N3 sees R1 (enemy 1 to its side) at FE 5364 9506, reported: 1.1 km away, moving in the open; seen to 3.0 km, reported within 2.0 km.
D1 08:10  nato    Report: enemy 1 at FE 536 950, moving. Confidence: reported. Source: N3, 1.1 km to the south-east. May be stale after D1 08:40.
D1 08:10  master  Contact 1 opened around FE 5332 9553: N3 sees R1 1.1 km away, reported, within its weapons' reach of 2.0 km. Units: N3, R1. Response window 30 min; first exchange at D1 08:10.
```

At the end, the run prints each unit's strength, readiness, preparation
and posture, and the contact it is still in.

**The replay** shows the fight as well as the moves:

- With **Both sides**, a line runs from each unit to each enemy unit it
  sees, in the watcher's color: solid when the sighting is confirmed,
  dashed when reported and dotted when suspected. Point at a line to see
  who sees whom.
- An orange star sits behind every unit in a contact, with the contact's
  number beside it. Contacts are the orange stretches of the timeline.
- With **NATO** or **Russia**, the map shows that side's picture: each
  enemy unit it knows of, where its last report puts it, in a square as
  wide as the report is precise (10 m, 100 m or 1 km). A "?" marks one
  only suspected. The symbol fades as the report ages, and its square is
  dashed when none of the side's units can see that enemy now.
- The units list gives each unit's strength, readiness and preparation,
  what it is doing, and the contact it is in.

**How units see and fight:**

- A unit sees an enemy unit when the enemy is within its sight distance
  and nothing on the map blocks the line between them: no hill, building
  or treetop. The distance shrinks for a small target, for one that
  stands still, for one among trees or buildings, and in rain or fog. A
  unit that is fighting gives itself away, as one that moves does.
- A sighting is confirmed, reported or suspected by how far inside that
  distance the enemy is. A report says when it may be stale, after 30
  minutes, and loses one step of confidence every 30 minutes.
- A contact starts when the ground two enemy units cover touches (close
  contact, with the 15-minute window), or when an armed unit sees an
  enemy, at reported or better, within its weapons' reach (routine
  contact, 30 minutes). In a town, buildings block most lines of sight,
  so units there mostly meet at close quarters.
- In the exchanges, the band counts cover for a unit among trees or
  buildings, and a crossing when the enemy has a river or lake on the
  straight line to it.
- A unit that gives ground or withdraws falls back about 500 m: to the
  place its instruction names if that is clear of the enemy, otherwise
  back the way it came, or else toward cover and its own side, by a
  route that keeps away from the enemy. With nowhere to go, a unit that
  withdraws stays, and one that gives ground loses a strength step
  instead.
- A contact pauses the moves of its units. Once it is over, a unit goes
  on with its move unless enemy units are near the rest of its way (S9),
  or its order says what it does: `after_contact` has it go on whatever
  is near, or wait for its next order. The log says which, and why.
- A contact ends once no two of its units have been engaged for a
  minute, and not while one of them is still falling back. A moment out
  of sight does not end the fight. Units out of each other's reach do
  not fight: an exchange that comes due while no two of them are engaged
  waits until two are again.

## A day on the map

Where units fight on a terrain map, they fight for the map's
**objectives**: the tiered sites in its `sites.toml` (see
[Map placeholders](#map-placeholders)), in place of the sector map's
control pairs and town control. The rule owner decided that NATO holds
every objective at the start. The rest are placeholders, C1 to C5 and
S10: see [Objective placeholders](#objective-placeholders).

- **Holding.** Infantry, and the carriers that bring their own, hold
  ground. Tanks, trucks and boats never do. Such a unit stands on an
  objective when it is within 100 m of it, not moving and not broken. A
  side takes an objective when one of its units stands on it, out of any
  contact, and no enemy unit does. While units of both sides stand
  there, it is contested, and the side that held it keeps it. Every
  change is public.
- **Protected sites**, such as churches, schools and memorials, are never
  objectives. An exchange fought within 100 m of one counts as fire on
  it, and the master record notes it for a later laws-of-war layer.
- **Ways on and off the map.** Each side may have ways on the map's
  edge: a place, such as a road where it leaves the map, or a stretch of
  the edge. A unit with an `arrives` time comes onto the map then, by its
  side's way nearest where it starts. An order to `leave` by a way takes
  a unit there and off the map: a formal withdrawal, after which it
  takes no further part.
- **The result.** At the end, a side that holds every primary objective,
  none of them contested, wins. If any primary objective is contested,
  the day is a draw, and the side holding more primary objectives, then
  more secondary, then more tertiary ones, has the stronger position.
  Otherwise neither side wins. When every unit of a side that can hold
  ground is broken or has left the map, while the other side holds every
  primary objective, the other side wins at once, and the day ends
  there.
- **Secondary conditions.** Preservation: the side that wins kept a
  larger share of its strength than the other side did. Evacuation: a
  side that does not win got every unit that is not broken off the map.

**The Sejny day** is an engine test that runs a whole day, from 08:00 to
22:00, with nobody at the controls: every response comes from a standing
instruction. A Russian motor rifle battalion's forward companies come on
in three waves along the south edge, between national road 16 and the
south-east corner. A NATO battle group holds Sejny and every objective.
A Lithuanian tank platoon joins it from the east on national road 16,
and two Polish platoons from the west on roads 653 and 651. NATO's supply
column leaves for Suwałki at 13:00. Rain falls at midday, and poor
visibility from 16:00 stands in for the dark. Run it, and write its
replay, with:

```sh
cargo run --release -p olive-drab -- run data/scenarios/sejny-day.toml --replay sejny-day.html
```

With seed 11, Russia's first wave seizes the crossings south of the
town, among them the bridge on national road 16, a primary objective.
Its second wave takes Hill 166 and the roads authority at the edge of
the town. NATO's counterattack at dusk takes the roads authority back,
while Russian infantry comes down from the hill and takes the junction
east of the town that the NATO carriers left. The run ends with the
result:

```text
D1 22:00  public  Result: neither side wins. NATO holds 10 of the 11 primary objectives and Russia 1, and none is contested. Objectives held: NATO 10 primary, 13 secondary and 17 tertiary; Russia 1 primary, 3 secondary and 1 tertiary.
D1 22:00  public  Secondary conditions. No preservation: nobody won. No evacuation: no side that did not win got all its unbroken units off the map.
```

After the units table, where a unit off the map says when it left, the
run lists every objective that changed hands or is contested, who holds
it and since when.

**In the replay**, objectives are diamonds, bigger for higher tiers,
filled in the color of the side that holds them, with an orange ring
while contested. Protected sites are rings. Each side's ways are arrows
on the map's edge, or dashed bands along it. Above the units list, a
panel counts who holds how many objectives of each tier, and gives the
result at the end. Diamonds on the timeline mark each objective taken. A
unit shows on the map only while it is on it, and the units list says
when it comes or went.

## A week on the map

A world that runs for days needs night, units that recover, help that
keeps coming, and an engine that never stops moving on. **The Sejny
week** tests all of them. The Sejny day goes on for seven days and
nights, from 06:00 on Tuesday 1 December 2026 to the same hour a week
later, under the real sun (see
[Day and night placeholders](#day-and-night-placeholders)). Russia's
battalion attacks in waves over the first days, with a second echelon on
Day 2 and more units on Days 3 to 5. NATO gets Polish and Lithuanian
platoons on Days 2 to 5. Fog lies on the mornings of Days 3 and 6, and
rain falls on the afternoon of Day 5. At dusk, and over a quieter Day 4
and Day 7, units observe and reorganize (see
[Watching and recovery placeholders](#watching-and-recovery-placeholders)).
Every response comes from a standing instruction, so the week runs with
nobody at the controls. Its orders are written in advance, so they do
not follow how the fighting goes: an order may find its unit broken, in
a fight or already there, and the log says so. Run it, and write its
replay, with:

```sh
cargo run --release -p olive-drab -- run data/scenarios/sejny-week.toml --replay sejny-week.html
```

With seed 17, units fight on five of the seven days, in 27 contacts,
none lasting over two and a half hours, and get their readiness or
strength back on every one of the seven. Russia takes the bridge on
national road 16 on the first morning. On the second, it takes the
bridge on road 653 in the middle of the town, then the police
headquarters, the commune office and the county office around it. On
the fifth, it takes the fire service headquarters. NATO takes back the
junction east of the town on the third, but its counterattack south on
the sixth does not get the bridges back. The week ends with the result:

```text
D8 06:00  public  Result: neither side wins. NATO holds 5 of the 11 primary objectives and Russia 6, and none is contested. Objectives held: NATO 5 primary, 13 secondary and 13 tertiary; Russia 6 primary, 3 secondary and 5 tertiary.
```

**Never stuck.** The engine only wakes when something is due, so
whatever a unit or a contact is in the middle of needs something due
that takes it on: a unit on its way, the end of its move; an open
contact, its next exchange; a resting unit, its next step of recovery;
an order waiting for a contact to end, a contact to wait for. A world is
stuck when one of them has nothing due, or something was due and never
happened: it would stay as it is for ever, such as a unit that never
gets where it is going or a contact that never ends.
[stuck.rs](sim/src/field/stuck.rs) lists each such thing, and
[tests/sejny_week.rs](sim/tests/sejny_week.rs) runs the week as a live
world runs, with a few orders typed in on the way and a check on its
history every ten minutes, and finds nothing stuck at any of them. It
also checks that every contact ends. Then it plays the week again from
its journal, whole, and cut off at noon on Day 4 and caught up to the
end in one go, as when the program stops and starts again days later,
and both come out the same, entry for entry. That is the gate of the
live engine, milestone 1 in the [roadmap](../docs/project/roadmap.md): a
seven-day world runs unattended, resumes from a save unchanged, and
never gets stuck. The checks on every pull request also make the week a
live world that began long ago (see
[Run a world live](#run-a-world-live)): one `world run` catches the
whole week up at once and saves it, and a second plays it again from
the save.

A release build plays the whole week in about 12 seconds on a four-core
cloud machine, so a world stopped for a week catches up in that time.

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
them. Those it first saw at the same moment come in an order of the
side's own, drawn from the seed.

The same scenario and seed always give the same day, roll for roll. That
makes any run repeatable: to show someone a strange result, give them the
scenario and the seed.

The Day 1 script is a test fixture for the code, not a designed scenario.
It exists so the engine can run a whole day from 08:00 to 22:00. The rule
owner may replace it.

## Run a world live

A **world** plays a scenario on a terrain map live, a second of world
time to each real second, from a real moment on. It saves as it goes,
and its clock never stops: while no program runs it, the next run
catches it up. Make one, then run it:

```sh
cargo build --release -p olive-drab
./target/release/olive-drab world new data/scenarios/sejny-day.toml worlds/sejny
./target/release/olive-drab world run worlds/sejny --side nato
```

`world new` makes the world's folder. With `--speed 60`, a minute of
world time passes each second, which helps to try things out. With
`--begins 2026-12-08T08:00:00+01:00`, the scenario's start time comes at
that moment instead of now. With `--begins wait`, the world waits at its
start until you type `begin` where it runs, so there is time to give the
first orders.

`world run` plays the world again from its journal, catches it up to
now, and prints what happened since it last ran. Then it prints each log
line as it happens, and takes orders, one a line: the side, the unit,
then what it does.

```text
nato N1 move FE 5371 9758
nato N1 move FE 5371 9758 via FE 5300 9700 taking 30
russia R2 hold on contact withdraw
nato N4 hold on contact hold withdraw at depleted withdraw to FE 5300 9800
nato N3 observe on contact withdraw
nato N5 reorganize
nato N6 leave road 653 west, toward Suwałki
nato N2 move FE 5371 9758 after contact wait
nato N1 instruct on contact withdraw
```

`hold`, `observe` and `reorganize` keep the unit where it is. Observing,
it sees farther; reorganizing, it gets back its readiness sooner, then
its strength, but sees less far (see
[Watching and recovery placeholders](#watching-and-recovery-placeholders)).
`instruct` changes only what the unit does on and after contact: it goes
on with what it is doing. An order can go on with `via REF`, `taking
MINUTES`, `on contact RESPONSE`, then `withdraw at STRENGTH` and
`withdraw to REF`, `after contact go on` or `after contact wait`, `as
NAME` and `purpose TEXT`: the fields of a scenario's order (see
[Write a scenario](#write-a-scenario)). A line of JSON, such as
`{"side":"nato","order":{"unit":"N1","action":"hold"}}`, works too.
`units` lists the units now, `help` says all this, and `quit` stops the
program. With `--side`, the world shows only what that side's commander
sees, and takes orders only for that side. When the input ends, as for
a world started with nothing to type into it, the world runs on without
orders until it ends.

`world show` catches the world up to now and prints its log, its units
and its objectives, as `run` does for a scenario, with `--json` and
`--replay` as there. It changes nothing in the folder.

**The folder** holds two files. `world.toml` names the scenario, the
real moment its clock began, once it has, and its speed. `orders.jsonl` is
its journal: every order given while it ran, written to the disk the
moment it is taken, and every ten minutes of world time a **check**, which
is how many entries the log had and a digest of them:

```text
{"at":"D1 08:16:03","side":"nato","order":{"unit":"N1","action":"hold","on_contact":{"response":"hold"}}}
{"at":"D1 08:21:53","check":{"entries":60,"digest":"ebe424d04d82d325"}}
```

**How a world resumes.** Given the same orders at the same moments, a
scenario always plays out the same, entry for entry. So the scenario and
the journal are the whole save: to resume, the world plays the scenario
again with the journal's orders, each at its moment, and compares each
check as it goes. With a release build, a whole Sejny day plays again
in about 5 seconds, and the Sejny week in about 15. If the
engine, the map or the rules changed since the world ran, in a way that
changes what happened, a check differs: the world stops there and says
so, instead of carrying on with a different past. `--accept-changes`
takes the history as it now plays out. For `run`, the journal is then
written again without the old checks and without any order the world
now refuses.

Nothing is lost when the program stops, however it stops, except an
order still being typed: a journal line cut off as it was written is
left out. Only one program can run a world at a time: it holds the
folder's `running.lock` locked while it runs.

Each time a running world writes a check, it also looks for anything
stuck in it (see [A week on the map](#a-week-on-the-map)), and prints a
warning for each thing it finds, once. So does `world show`. A world is
never stuck unless the engine has a fault, so such a warning is worth
reporting.

## Serve a world

`world serve` runs a world for players who join it over the network,
each in a **seat**: a place on one side for good, with all of that side's
units or some of them. A seat's player learns only what their side may
know (see [What a side may know](#what-a-side-may-know)), and orders only
the seat's units. A world for two players, one on each side, with none
of the scenario's scripted orders, goes:

```sh
./target/release/olive-drab world new data/scenarios/sejny-day.toml worlds/sejny --script none
./target/release/olive-drab world invite worlds/sejny nato
./target/release/olive-drab world invite worlds/sejny russia
./target/release/olive-drab world serve worlds/sejny --listen 0.0.0.0:7820
```

`--script` says whose scripted orders the world plays: `all`, the
default, `none`, `nato` or `russia`. To play NATO against the scenario's
Russian script, make the world with `--script russia`.

`world invite` adds a seat and prints its **invite code**, such as
`QF7M-2KXD-9TWB`, to send to the player. A code takes its seat once. A
seat is named for its side and a number, such as `NATO 1`, unless
`--name` names it, and it commands every unit of its side unless
`--units N1,N2,N3` gives it some. Seats may share units, so a battalion
seat with every unit of a side can stand beside company seats.
`world invite worlds/sejny --seat "NATO 1"` gives a seat a new code, and
its old code and its player's token stop working. `world seats` lists
the seats; the folder keeps them in `seats.toml`.

`world serve` catches the world up, then serves it. The world runs on as
`world run` would run it, saving as it goes. The server's window says who
takes a seat and who leaves, and nothing that happens in the world, so
the host can play too. Type `seats`, `invite nato`,
`invite russia R1 R2 as 1st company` or `reopen NATO 1` there, `help` for
all of it, and `quit` to stop. A world made with `--begins wait` lets its
players join, look around and give their first orders, and its clock
starts once you type `begin`.

Without `--listen`, the server takes connections from the same computer
only. With `--listen 0.0.0.0:7820`, it takes them from other computers
too: do that only on a private network, such as a Tailscale network, since
the connections are not encrypted yet.

A player joins with the server's address and their code:

```sh
./target/release/olive-drab join ws://100.64.0.7:7820 --invite QF7M-2KXD-9TWB --player Alex
```

The server gives a **token** for the code, which the console prints:
from then on the player joins with `--token` instead. A newer connection
to a seat takes it from an older one. The console prints the side's log
as it comes, and takes orders written as for `world run`, without the
side: `N1 move FE 5371 9758`. `units`, `enemies`, `objectives` and
`ways` list what the side knows now, and `quit` leaves the seat while
the world runs on. With `--bot`, a simple bot plays the seat until the
world ends. With `--record FILE`, every message from the server goes
into a file too.

The [desktop client](../client/README.md#join-a-world) joins the same
way, with the address and the code, shows the side's view on the map,
and gives orders from it. Any program can be a client: the messages are in
[the world server's protocol](../docs/reference/protocol.md).

## Run a world for one player

`solo` makes a world, invites its one player and serves it, all in one.
The desktop client runs it when somebody
[plays alone](../client/README.md#play-alone):

```sh
./target/release/olive-drab solo worlds/alone --scenario data/scenarios/sejny-day.toml --side nato
```

If the folder holds no world yet, this makes one: the player commands
every unit of `--side`, the scenario's script commands the other side, and
the world waits at its start, as with `--begins wait`. Then it serves the
world to this computer only, on a free port. It talks in lines with the
program that started it. On its output come JSON objects, one a line:

```text
{"type":"serving","address":"ws://127.0.0.1:41423","invite":"NJ5Q-RE4F-SW7S","world":"Sejny, a whole day","side":"nato","begun":false}
{"type":"begun","began":1797962093,"ends":1798012493}
{"type":"stopped","at":"D1 08:00:01"}
```

| `type` | What it says |
|---|---|
| `serving` | Where to join the world, `address`, and the `invite` code to join it with, a new one each time; the `world`'s name and the player's `side`; and whether its clock has `begun`. If so, also when it `began` and when it `ends`, in seconds since 1970. |
| `begun` | The world's clock runs from now on: when it `began`, and when it `ends`. |
| `note` | What a server's window would say, such as who took the seat, in `text`. |
| `stopped` | The program has saved the world and stopped, with the world's clock at the time `at`. |
| `failed` | The program could not go on, for this `reason`. `changed` is true when the world's history would play out differently now, as after a change to the engine: `--accept-changes` then takes it as it now plays out. |

On its input, it takes `begin` and `quit`, one a line. It also stops when
its input ends, so it does not outlive the program that started it. Give
`--scenario` for a world made before, too, if its scenario's file may have
moved since. `--speed` works as for `world new`.

## What a side may know

People on both sides play a world, and each must learn only what their
side could know. The world server works out, for each side, its **view**
of the world. It sends each player, in their **seat**, a snapshot of
that view, then each change to it, in the messages of the
[world server's protocol](../docs/reference/protocol.md). A side's view
holds:

- the world's name, its map, its clock, its start and end, and whether it
  has begun;
- the light and the weather in force, which everyone sees;
- its own mission, its own units, all about them and what their types can
  do, and its own ways on and off the map;
- its picture of the enemy: the latest report of each enemy unit it has
  seen, under its own label for it, such as `enemy 3`, and placed only
  as precisely as the report;
- who holds each objective, which the rules make public, and which of its
  own units stand on it;
- the open contacts its units are in: when the next exchange comes, the
  enemy units it was told are in them, by its own labels, and what the
  last exchange did to its own units. How often exchanges come is known
  to both sides in a contact. An enemy unit that joins or leaves one
  unseen changes nothing here before the next exchange, when each side is
  told whom its units fought;
- the public log entries and its own, numbered in its own log, so that
  the numbers say nothing of the entries it doesn't get. Each comes in
  plain words too, made from no other entries than those
  ([plain.rs](sim/src/field/plain.rs));
- what an order to one of its units would do, when a player asks before
  giving it: the way it would take and how long, the enemy it would pass,
  what it would recover where it stands, and where it would fall back to.
  The engine works that out as it would carry the order out
  ([preview.rs](sim/src/field/preview.rs)), but by the side's own reports
  of the enemy, so it is wrong where they are;
- why a unit of its own that was to fall back found nowhere to go, and
  what would become of a move that a contact paused. Both go by the side's
  reports too. The engine decides by where the enemy units in the contact
  really are, so a unit can stay though by its side's reports there was a
  way out. Then the side is told no more than that the enemy is not where
  its reports put it;
- once the world has ended, how it went for the side: the result, who holds
  how many objectives and which changed hands, what the side kept of its
  strength, and what each of its units went through
  ([summary.rs](sim/src/field/summary.rs)). What the enemy kept of its
  strength is in it only when one side won, since the public log compares
  the two then.

Nothing else reaches a seat: not the enemy's units, names, callsigns,
orders or ways, not who saw whom, not the dice's seed, and not the
master record.

Nor may *when* something reaches a seat say more than what it says.
Units look about only **on the beat**: every 10 seconds from the
world's start, on every beat while anything moves, a side has an enemy
in view or a contact is open, and otherwise on the first beat after
anything happens. Contacts open, grow and end, exchanges come and
objectives change hands only on the beat too. So a side's reports,
contacts and the public changes come at the same seconds whatever the
enemy did between beats and whenever it gave its orders. Only what
happens to a side's own units, such as one arriving, comes at the very
second. And the enemy units a side first learns of at the same moment
get their labels and their reports in an order of the side's own,
drawn from the seed, never in the order the scenario lists them.
Contacts that open at the same moment are numbered in an order drawn
from the seed too.

**How it is tested.** The leak tests in
[crates/server/tests/fog.rs](server/tests/fog.rs) play the Sejny day for
each side twice: once as written, and once with every one of the enemy's
units, callsigns, orders, purposes and ways renamed. The side's seat
must get the same messages both times, byte for byte, since anything
that depends on those names is something the side can't know. Another
test gives orders to an enemy unit that the side never sees, at odd
seconds, and checks that the side's messages don't change. A third has
that unit set off at an odd second, unseen, while the world is quiet,
and checks that the side's reports of the enemy it does see come at the
same seconds. In all three, the seat also asks every four hours what a
move and an order to hold would do for each of its units, and must get
the same answers. Three more check that a side is told what the types of
its own units can do and nothing of any other type, that its log is
numbered in order, and that a fresh snapshot agrees with the updates
before it. In the engine, [situation.rs](sim/src/field/situation.rs)
checks that a side learns of an enemy unit that joins a contact unseen
only at the next exchange, and [world.rs](sim/src/field/world.rs) that
whatever happens at odd seconds, reports and contacts come on the beat,
and that two enemy units first seen together, or two contacts opened
together, come in the scenario's order only about half the time, over 40
seeds.

Over the network, in [crates/server/tests/gate.rs](server/tests/gate.rs),
two bots play the Sejny day against each other, one on each side, at an
hour of world time each second. Every name on each side carries a tag of
its own, and neither bot may receive the other side's tag, anything the
other bot wrote, or the seed. Each must get its side's whole log, in
order, and fight. In
[crates/server/tests/network.rs](server/tests/network.rs), an order for a
unit the seat doesn't command is refused in the same words whether the
unit is the enemy's or doesn't exist.

**What the tests changed.** They found five leaks in the engine, now
closed:

- The scenario's start entry, which is public, gave the dice's seed.
  With the seed and the scenario, anyone could work out every roll to
  come. The seed is now in the master record only.
- The end entry, also public, named every unit still moving on both
  sides. Each side now gets its own list.
- "Evacuation achieved" named the units that left the map. It now
  counts them.
- An exchange dealt with the units in it in the order of their names,
  so what the enemy's units were called could change how a side's own
  units fared. It now takes them in the scenario's order. That changes
  a few reports in the Sejny week, but not one contact, objective or
  result.
- Units looked about at every moment anything happened, and every 10
  seconds from the last. So a report, a contact or an objective's change
  could come at the very second of an enemy order or move the side
  never saw, and that second set when units looked from then on. Labels
  for enemy units first seen together, and the numbers of contacts
  opened together, followed the scenario's order. Looking on the beat,
  and an order drawn from the seed, closed both. With the timing
  changed, the contacts of the Sejny contact test and the Sejny week
  come out differently (see
  [See and fight on the map](#see-and-fight-on-the-map) and
  [A week on the map](#a-week-on-the-map)); the Sejny day still ends the
  same. Worlds saved before need `world run --accept-changes` once.

## How the engine works

- A **scenario file** names the map, the rule numbers, the sides, the
  units, the weather windows, and a script of orders, each with the time
  it arrives. See [Write a scenario](#write-a-scenario).
- The engine keeps a list of **scheduled moments**: an order arriving, a
  unit entering a sector, a response window closing. Its clock counts
  seconds, and it jumps from one moment to the next instead of ticking
  through the time in between. On the sector map every duration in
  today's rules is a whole number of minutes, so everything happens on a
  whole minute. On a terrain map, units cross rivers and arrive at any
  second. The log shows seconds only when a moment falls between
  minutes.
- Once everything due at a moment has happened, the engine checks for
  **contact**, updates what each side **sees**, and recomputes
  **control**. On a terrain map it does so only on the beat, every 10
  seconds from the start, on the first beat after anything happens (see
  [What a side may know](#what-a-side-may-know)).
- On a terrain map, orders can also arrive **while the world runs**, at
  any second, not only from the script. The engine checks each one as a
  scenario's order is checked, and refuses it, with the reason, if it is
  for a unit the commander's side doesn't have, for a unit not on the
  map, or has a mistake in it. An order it takes reaches the unit that
  second, after everything else due then, and units look on the next
  beat; for now it takes no time to travel down a chain of command. Given at the same moments, the same
  orders always give the same run, however often the world is checked in
  between. That is how a world is saved: as its orders, in a journal.
  See [Run a world live](#run-a-world-live).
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

A scenario on a terrain map is a little different. The
[Sejny contact script](../data/scenarios/sejny-contact.toml) is a
commented example. It names a `terrain` folder and a `stats` file
instead of a `map`. Each unit has a `type` from the stats file and
stands `at` a grid reference. An order's `action` is `move`, with `to`,
optional `via` points and `at_least_minutes`, or `hold`, `observe` or
`reorganize`, which stop the unit where it is: a unit that observes sees
farther, and one that reorganizes gets back its readiness and strength
out of contact. An order to `instruct` only changes the unit's
instructions, `on_contact` and `after_contact`. The `on_contact`
instruction takes a grid reference as `withdraw_to`. Units see and fight
each other, by the response windows in `timing` and the band,
consequences and default responses in `judgment`, with dice from the
`seed`. A scenario that says `contact = false` tests movement alone and
needs none of the three, as in the
[Sejny movement script](../data/scenarios/sejny-movement.toml).

On a terrain map, each side may also have a `mission`: what it is there to
do, in words, for its players to read when they take their seats. The
engine does nothing with it. A side may list its **ways** on and off the
map, as `[[sides.nato.ways]]` tables, each with a `name` and either `at`,
a grid reference for one place, or `from` and `to`, the two ends of a
stretch of the map's edge. A way must lie within 100 m of the edge, and
a stretch along one edge: both its ends within 100 m of the same edge. A
unit with `arrives`, a time, comes onto the map then, by its side's way
nearest where it starts, which must be within 100 m of one, and takes
no order before then. An order to `leave`, with `by` naming one of the
side's ways, takes the unit to the nearest point of that way, by any
`via` points, and off the map. The
[Sejny day](../data/scenarios/sejny-day.toml) has all three.

A scenario on a terrain map can have **day and night**. Give it the
`date` of Day 1, such as `"2026-12-01"`, and `utc_offset`, how far its
clock runs ahead of UTC, such as `"+01:00"` for Polish winter time.
The engine then works out from the real sun, over the middle of the
map, when the sun sets and rises and when twilight begins and ends,
and logs each change for both sides, with when the next one comes.
Twilight and night slow movement and shorten sight, as weather does
(L1 and S11: see [Day and night placeholders](#day-and-night-placeholders)).
A scenario without a `date` has daylight all the time. In a replay, the
land darkens in twilight and more at night, and grey bands on the time
bar mark when.

| Order field | Meaning |
|---|---|
| `at` | When the order arrives, such as `"12:00"`. |
| `unit` | The unit's id. |
| `action` | `move`, `prepare`, `observe` or `hold`. On a terrain map, `move`, `hold`, `observe`, `reorganize`, `leave` or `instruct`. |
| `to`, `route` | For a move: where to, and every sector entered on the way. Without a route, the engine takes the fastest one. |
| `unknown_route` | `true` adds the 30 minutes for an unknown route. |
| `at_least_minutes` | A slower, deliberate move that takes at least this long. |
| `sector` | For `observe`, on the sector map: the neighboring sector to watch. On a terrain map, a unit that observes watches all around it. |
| `by` | For `leave`, on a terrain map: the name of one of the side's ways. |
| `on_arrival` | `hold` or `prepare` once the move ends. |
| `on_contact` | The standing instruction: a `response` (`hold`, `probe`, `attack`, `prepare`, `reserve`, `commit` or `withdraw`), and optionally `withdraw_at`, a strength such as `"depleted"`, and `withdraw_to`, a sector, or a grid reference on a terrain map. |
| `after_contact` | On a terrain map, for `move`, `leave` or `instruct`: what becomes of a move that a contact pauses. `go_on` has it go on once the contact is over, and `wait` has the unit wait for its next order. Without it, the engine decides (S9). |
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

## Export a map for the desktop client

The [desktop client](../client/README.md) draws a terrain map from three
files that `client-map` writes:

```sh
cargo run -p olive-drab -- client-map
```

With no folders named, it reads `data/map/sejny` and writes to
`client/map/sejny`, where the client looks. To export another map, or to
write somewhere else, name the folders:
`client-map <map folder> <out folder>`.

| File | What it holds |
|---|---|
| `cover.png` | The land cover, a pixel to each 5 m cell, in the colours of the map builder's preview, with wet ground tinted. |
| `relief.png` | The ground's shading, as if lit from the north-west, in grey: 180 on flat ground, lighter on slopes that face the light and darker on slopes that face away. Slopes are drawn twice as steep as they are, as in the preview, so that low hills show. |
| `map.json` | The map's name, its credit, and its frame on the grid, the same as a snapshot's `world.frame`; the 1 km grid lines with their labels; every building, already cut into triangles, with its outlines; the roads, watercourses, barriers and crossings; the names of places and lakes; and the objectives and protected sites, with their grid references. |

Places in `map.json` are metres east and north of the map's south-west
corner, as in the [protocol](../docs/reference/protocol.md). The client
does no sums on the map beyond drawing it: the colours, the shading, the
grid and the triangles all come from here, so any client could draw the
same files. `map.json` has a `format` number, and the client refuses a
format it does not know.

## Where each rule lives

| Rule page | Code |
|---|---|
| [Timing](../docs/reference/prototype/timing.md): the scenario clock, the movement aid, action times, conditions | [clock.rs](sim/src/clock.rs), [movement.rs](sim/src/movement.rs), [world.rs](sim/src/world.rs) |
| [Map and terrain](../docs/reference/prototype/map-and-terrain.md): sectors, terrain, the river, control pairs | [map.rs](sim/src/map.rs) |
| [Contact and combat](../docs/reference/prototype/contact-and-combat.md): triggers, response windows, the resolution sequence, consequences, reports | [contact.rs](sim/src/contact.rs), [observe.rs](sim/src/observe.rs), [dice.rs](sim/src/dice.rs), [judgment.rs](sim/src/judgment.rs); on a terrain map [field/contact.rs](sim/src/field/contact.rs), [field/retreat.rs](sim/src/field/retreat.rs), [field/resume.rs](sim/src/field/resume.rs), [field/sight.rs](sim/src/field/sight.rs), [field/picture.rs](sim/src/field/picture.rs) |
| [Control and victory](../docs/reference/prototype/control-and-victory.md): control pairs, town control, the result | [control.rs](sim/src/control.rs), [world.rs](sim/src/world.rs); on a terrain map, objectives in their place, [field/control.rs](sim/src/field/control.rs) |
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

### Movement placeholders

Moving freely on a real map needs stats for every type of unit and kind
of ground. The rule owner decided the crossing rules; none of these
numbers has been decided. They were proposed with free movement, and
every one of them is in
[data/rules/stats.toml](../data/rules/stats.toml), with a comment on how
the engine uses it.

| | The call | Placeholder |
|---|---|---|
| S1 | Speed | On foot: 4 km/h on roads and paths, 3 on open ground, 2 in woods, 1.5 in scrub, 0.5 through buildings. Wheeled: from 60 km/h on national road 16 down to 15 on forest rides, 15 on open ground, 5 in scrub, never in woods or buildings, and never on paths or alleys. Tracked: 40 km/h on main roads, 20 on open ground, 4 in woods. Marsh and other wet ground halves the speed on foot, and cuts it to a quarter wheeled and to 0.3 tracked. |
| S2 | Slope | Each 1% of climb adds 4% to the time on foot, 3% wheeled and 2% tracked. Going down, each 1% beyond 10% adds 2%. Wheeled vehicles cannot cross ground steeper than 40%, tracked ones 60%, and people on foot 100%. |
| S3 | Small water | A ditch takes 20 seconds to cross on foot, 30 tracked and 2 minutes wheeled; a stream 1, 1.5 and 5 minutes; a ford 1, 1 and 2 minutes. Roads cross ditches and streams on culverts. |
| S4 | Barriers | Hedges, walls and steep banks stop wheeled vehicles, and walls stop tracked ones. Crossing a hedge takes 30 seconds on foot and 20 tracked; a wall or a steep bank 1 minute on foot. Roads cross them all. |
| S5 | Weather | Heavy rain makes moving take 1.1 times as long on roads and 1.3 times off them; poor visibility 1.2 and 1.3 times. |
| S6 | Unit types | Infantry on foot; infantry with assault boats, 3 km/h on the water and 10 minutes to launch; trucks; amphibious wheeled carriers, 9 km/h on the water, and tracked carriers, 7 km/h, each 5 minutes to go in; tanks; and a patrol boat, 20 km/h. Each covers ground from 30 m wide for the boat to 200 m for tanks. |

The logic is in [crates/sim/src/field](sim/src/field/mod.rs): the stats
in [stats.rs](sim/src/field/stats.rs), the crossing rules in
[costmap.rs](sim/src/field/costmap.rs), and slope and routes in
[route.rs](sim/src/field/route.rs).

### Sight and contact placeholders

Seeing and fighting on a real map needs three of the calls above made
again from where the units really are, and new stats for each type of
unit. None of these has been decided. They were proposed with sight and
contact, and the numbers are in
[data/rules/stats.toml](../data/rules/stats.toml) with the rest. J3 to J5
are the same as on the sector map. On the map, "shares the enemy's
sector" in J4 means that the ground the two units cover touches.

| | The call | Placeholder |
|---|---|---|
| J1 on the map | When units are in contact | A contact opens when the ground two enemy units cover touches, closer than half their two footprints added up (close contact, 15-minute window), or when an armed unit sees an enemy at "reported" or better within its weapons' reach (routine, 30 minutes). A side whose picture put none of the enemy's units in it within 1 km of where they are, at "suspected" or better, is caught by surprise. Two units stay engaged while their two footprints added up still reach from one to the other, or while one sees the other within its weapons' reach at "suspected" or better. A contact ends once no two of its units have been engaged for a minute (S9), and not while one of them is still falling back. Broken units never start or hold a contact. |
| J2 on the map | Who sees whom, and how sure | A unit sees an enemy no farther than its sight distance, times the enemy's size, times its cover (1 in the open, 0.2 among trees, 0.3 among buildings), times 0.5 if it stands still, times the weather's sight. Nothing on the map may block the line from the watcher's eyes to the top of the enemy. Within a third of that distance the sighting is confirmed, within two thirds reported, and beyond that suspected. A unit fighting in the watcher's contact counts as moving. A report gives the enemy's place to 10 m when confirmed, 100 m when reported and 1 km when suspected, and ages as on the sector map. |
| J6 on the map | Where a unit falls back to | About 500 m away from the enemy: to the place its instruction names, if its side knows of no enemy within 500 m of it and the way there keeps clear of the enemy; otherwise back the way it came, if it has come at least 250 m; otherwise to the best of 16 places around it, one every 22.5 degrees, preferring the end among trees or buildings, then nearest a unit of its own side that stands farther from the enemy, then farthest from the enemy. The route may be at most twice as long, must end at least 250 m away and farther than now from every enemy unit in its contact, and keeps 500 m from every enemy its side knows of, or comes no more than 50 m nearer one already closer. When a unit finds nowhere to go, its side is told what shut each way, as far as it knows. |
| S7 | Sight | How far each type sees a moving vehicle platoon in the open in clear weather: trucks 1 km, infantry 1.5 km, carriers and the patrol boat 2 km, tanks 3 km. Infantry makes half the target a vehicle does, a patrol boat 0.8. Eyes stand 1.7 m above the ground on foot and 2.5 to 3 m in vehicles and boats; targets stand from 1.5 m tall on foot to 3 m for trucks. Heavy rain halves sight, and poor visibility cuts it to 15%. A side hears again of an enemy in view when it starts or stops moving, is seen more surely, or has moved 500 m. |
| S8 | Weapons | Infantry 600 m, the patrol boat 800 m, wheeled carriers 1 km, tracked carriers 1.5 km, tanks 2 km. Trucks have no weapons to fight with: they never start a contact by sight, and withdraw from one unless told otherwise. |
| S9 | Contact on the map | A unit falls back about 500 m. A contact ends once no two of its units have been engaged for 60 seconds; until then, an exchange that comes due waits until two are engaged again. When a contact ends, a move it paused closes instead of going on if the rest of the route passes within 500 m of an enemy the side knows of, or of an enemy unit the unit fought, unless the unit was attacking; and the move of a unit that probed closes as it probes. An order can say otherwise with its `after_contact`: go on, whatever enemy is near and after a probe too, or wait for the next order. Whatever it says, a broken unit stays where it is, and an order that would move it closes; and a move closes when the unit gives ground, withdraws, or is beaten off as it attacks. |

The logic is in [sight.rs](sim/src/field/sight.rs) (J2),
[picture.rs](sim/src/field/picture.rs) (reports),
[contact.rs](sim/src/field/contact.rs) (J1),
[retreat.rs](sim/src/field/retreat.rs) (J6) and
[resume.rs](sim/src/field/resume.rs) (a move after a contact), and the
stats in [stats.rs](sim/src/field/stats.rs).

### Objective placeholders

On a terrain map, tiered objectives take the place of the rules' control
pairs and town control. The rule owner decided that NATO holds every
objective at the start, and that a side may leave the map to the east or
west, or come on from there. None of the rest has been decided. The
numbers are in [data/rules/stats.toml](../data/rules/stats.toml) with the
others.

| | The call | Placeholder |
|---|---|---|
| C1 | Holding an objective | A unit that can hold ground (S10) stands on an objective when it is within 100 m of it, not moving and not broken. A side takes an objective when one of its units stands on it, not in a contact, and no enemy unit does. While units of both sides stand there, it is contested, and the side that held it keeps it. With nobody there, the last side to hold it keeps it. |
| C2 | The day's result | At the end, a side that holds every primary objective, none contested, wins. If any primary objective is contested, the day is a draw, and the side holding more primary objectives, then more secondary, then more tertiary ones, has the stronger position: a narrative result, not a win. Otherwise neither side wins. |
| C3 | A side that can no longer field a force | A unit leaves the map only by an order to leave by one of its side's ways, once it gets there: a formal withdrawal. When every unit of a side that can hold ground is broken or has left the map, while the other side holds every primary objective, none contested, the other side wins at once. Units still to come onto the map count as able. |
| C4 | Secondary conditions | Preservation: the side that wins kept a larger share of its strength points (as J3 counts them) than the other side did. A unit that left the map counts at its strength when it left. Evacuation: a side that does not win has a unit that is not broken, and every such unit has left the map. |
| C5 | Fire on protected sites | An exchange in which a unit stands within 100 m of a protected site counts as fire on it. The master record notes it for a later laws-of-war layer. |
| S10 | Objectives' numbers, and who holds ground | 100 m to stand on an objective, and 100 m from a protected site. Infantry, infantry with assault boats and both kinds of carrier hold ground; tanks, trucks and the patrol boat do not. |

The logic is in [control.rs](sim/src/field/control.rs), and the ways in
[scenario.rs](sim/src/field/scenario.rs) and
[world.rs](sim/src/field/world.rs).

### Day and night placeholders

Worlds that run for days need night. When it falls comes from the real
sun; what it does is a placeholder. Neither has been decided by the rule
owner. They were proposed with the live engine, and the numbers are in
[data/rules/stats.toml](../data/rules/stats.toml) with the others.

| | The call | Placeholder |
|---|---|---|
| L1 | When it is day, twilight or night | From the sun's height over the middle of the map, by NOAA's solar calculator, which agrees with published tables to the minute: day while the top of the sun is above the horizon, twilight from sunset until the sun is 6 degrees below the horizon (civil twilight) and again before sunrise, night in between. The light changes on the first whole minute of the clock that has the new light. |
| S11 | The dark | Twilight makes moving take 1.1 times as long off the roads, and units see 60% as far. At night, moving takes 1.2 times as long on roads and 1.5 times off them, and units see a quarter as far. Where weather and the dark come together, the larger slowing and the shorter sight count. |

The logic is in [light.rs](sim/src/field/light.rs), and the numbers'
checks in [stats.rs](sim/src/field/stats.rs).

### Watching and recovery placeholders

Worlds that run for days need units that recover. The rules say a shaken
unit recovers "after a reorganization period", and that a depleted one
must reorganize before another deliberate attack, but not how long that
takes or what it brings back. None of these has been decided by the rule
owner. They were proposed with the live engine, and the numbers are in
[data/rules/stats.toml](../data/rules/stats.toml) with the others.

| | The call | Placeholder |
|---|---|---|
| S12 | Watching | A unit ordered to observe stands where it is and sees half as far again as one that holds. One ordered to reorganize sees only half as far. In a contact, these count only until the unit's first exchange, which sets its posture. |
| S13 | Recovery out of contact | A unit on the map that stands still out of contact, with no order waiting for a contact to end, and is not observing, gets its readiness back a step at a time: shaken to recovering, then recovering to steady. A step takes an hour while it holds, and half an hour while it reorganizes. A unit that reorganizes, once steady, gets its strength back a step every two hours: broken to depleted, depleted to pressured, pressured to fresh. Steady and fresh, it has finished, and holds. Moving, a contact or an order to observe loses the step under way. |

A unit goes back to what its last order to stand said, holding,
observing or reorganizing, once a contact ends, even where it fell back
to. An order to observe or reorganize given during a contact waits for
it to end, as a move does; an order to hold does not. A broken unit
still starts an order to hold, observe or reorganize when its contact
ends, though an order that would move it closes.

The logic is in [recovery.rs](sim/src/field/recovery.rs) (S13) and
[world.rs](sim/src/field/world.rs) (S12), and the numbers' checks in
[stats.rs](sim/src/field/stats.rs).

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
4. On the sector map, nothing brings readiness back yet, because there
   is no Reorganize action there: a shaken unit stays shaken all day. On
   a terrain map, units recover out of contact (S13, questions 54 to
   57). What should restore it?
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
    move order closes. On a terrain map, an order can say that the move
    goes on (question 40).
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
questions at any grid reference (see [Ask the map](#ask-the-map)), and
units move over it by the rule owner's crossing rules (see
[Move on the map](#move-on-the-map)): footbridges and paths carry
infantry but not vehicles, the river can be crossed away from a crossing
with a boat or a river-crossing vehicle, and lakes only by amphibious and
naval units. Russia attacks from the south-east; NATO's reinforcements
and its way out run east into Lithuania or west, deeper into Poland.

19. Are T1 to T4 a good starting point? Any tier can be changed in
    `sites.toml`.
20. T2 makes every road bridge over the Marycha on a secondary or
    tertiary road primary, so the bridge on road 651 north-west of the
    town is primary, like the three in the town and the one on DK16 south
    of it.
21. The map holds 8 hills (T3) and 9 road junctions (T4) as tertiary and
    secondary objectives. Are those worth holding, or should some go?

**Moving on the map**

22. Are S1 to S6 a good starting point? Any number can change in
    `data/rules/stats.toml`.
23. Bridges have no weight limit yet. The map knows the capacity of some
    bridges, from 8 to 80 tonnes, but every road bridge carries every
    vehicle.
24. A boat or an amphibious vehicle can use any river or lake water,
    however narrow. In the test script the patrol boat goes from the lake
    along the Marycha into the town. Should boats keep to wider water?
25. Slope is judged along the way a unit moves. Crossing a slope on a
    slant is gentler than climbing it head-on, so a unit can cross on a
    slant ground it could not climb, and nothing limits how steeply a
    vehicle may lean sideways.
26. A road or track over a river or lake needs a mapped bridge or ford.
    The Sejny map has five 5 m cells where a forest ride runs over water
    with neither, and no vehicle crosses there.
27. A unit is a point. Its footprint does not change how it moves: a
    tank platoon goes wherever one tank can. It only decides when two
    enemy units are in close contact (J1 on the map).
28. A unit takes the quickest route. Nothing yet makes an ordered move
    prefer cover, keep to known roads or keep away from the enemy. Only
    falling back does (J6 on the map).
29. The weather when an order starts holds for the whole move, as in the
    sector rules. A new order for a moving unit stops it where it is and
    starts from there at once.
30. A unit within 10 m of where it was sent is there. A place it cannot
    stand on becomes the nearest place within 300 m that it can.
31. A ford's time counts once, on the way in, however wide the river.
    The seconds for a ditch, stream or barrier are spread over its 5 m
    cell. A unit never cuts diagonally past the corner of a cell it
    cannot enter.

**Seeing and fighting on the map**

32. Are J1, J2 and J6 on the map, and S7 to S9, a good starting point?
    Any number can change in `data/rules/stats.toml`.
33. In a town, buildings and garden trees block most lines of sight, so
    units in Sejny mostly meet at close quarters, often both by surprise.
    A tank platoon sees an infantry platoon standing still in a wood only
    within 150 m. Is that the feel wanted?
34. The band counts strength points the same for every type: a fresh tank
    platoon and a fresh infantry platoon are both 3. Weapons' reach
    decides only when a contact can start, not how it goes: tanks
    trading fire at 1.1 km use the same band as infantry meeting at
    60 m. Should type and range count in the exchange?
35. A unit sees all around it, every 10 seconds, and sees an enemy whose
    top shows above whatever is in the way: a tank behind a crest with
    only its turret showing is seen as a whole one. There is no Observe
    order on the map yet.
36. Surprise can come with any contact, even one opened by sight at long
    range, when the side's picture put none of the enemy near. Both sides
    can be surprised at once, as on the sector map (question 3).
37. A unit falling back knows where the enemy units in its own contact
    really are, whatever its side's picture says, as the sector engine
    keeps a unit falling back out of its contact's sectors. It keeps away
    from the rest of the enemy only as far as its side knows of them.
38. A unit falling back goes back the way it came first, when it has come
    far enough: it knows that ground, and the enemy most likely lies
    ahead. Should cover or its own side come first instead?
39. A unit falling back stays in its contact until it gets there, and the
    contact does not end while it falls back. Otherwise a contact ends
    once no two of its units have been engaged for a minute (S9), so a
    unit that drops out of sight for a moment, such as one falling back
    past a house, does not open a new contact, with a fresh exchange,
    seconds later. No exchange is fought in that minute: one that comes
    due waits until two units are engaged again, and comes within 10
    seconds of that. Before each exchange, a side hears again, as
    suspected, of each enemy unit it is fighting that its picture has
    lost.
40. When a contact ends, each paused move goes on, unless the unit was
    not attacking and the rest of its route passes within 500 m of an
    enemy its side knows of, or of an enemy unit it fought. A broken
    unit holds where it is, or where it fell back to, and an order that
    would move it closes, even one its commander sent during the
    contact. The rule owner decided on 22 December 2026 that an order can
    say otherwise: that the move goes on, or that the unit waits for its
    next order. Is this still the right call for an order that says
    neither?
41. When a unit in one contact comes into contact with a unit in
    another, the two contacts become one, with the older number, the
    shorter response window and the earlier next exchange.

**Objectives and the day on the map**

42. Are C1 to C5 and S10 a good starting point? The numbers can change
    in `data/rules/stats.toml`.
43. A unit in a contact cannot take an objective, though it can contest
    one and keep one its side holds: while it is still fighting, it has
    not won the ground. Without that, Russian infantry in the Sejny day
    took the county office at the very moment a contact stopped it
    there. Is that right?
44. An objective is a point, and anywhere within 100 m of it counts as
    standing on it, for a bridge and a town hall alike. Should larger
    sites, such as a hill or the town, count by their area?
45. NATO holds every objective at the start, even where it has no unit,
    such as the junction at Poryrze where Russia comes onto the map.
    Russia takes those by walking in.
46. The Sejny map has 11 primary objectives: 8 in the town, and the
    substation, the bridge on national road 16, 5 km south of the town,
    and the bridge on road 651, 5 km north-west of it. To win, a side
    must hold every one of them at 22:00, none contested. In the Sejny
    day, Russia takes the bridge on national road 16, so neither side
    wins. Should only the town's primary objectives decide the day, or
    should the result weigh how many each side holds?
47. Only units that can hold ground take, hold or contest an objective:
    a tank platoon parked on a bridge does not stop the enemy's infantry
    taking it. Should tanks contest?
48. A unit comes onto the map at its time, by its side's way nearest
    where it starts, wherever the enemy is. A unit that leaves never
    comes back. Units still to come count as able to fight (C3).
49. Night comes from the real sun only in a scenario that gives the
    `date` of Day 1. The Sejny day gives none, and poor visibility from
    16:00 stands in for the dark there.

**Day and night**

50. Are L1 and S11 a good starting point? Any number can change in
    `stats.toml`.
51. The dark when an order starts holds for the whole move, as weather
    does (question 29): a column that sets off at dusk keeps its
    daylight pace all night. Should a move slow down when night falls,
    and speed up again at first light?
52. Night shortens every unit's sight alike. Should units with thermal
    sights, such as tanks and carriers, see farther at night than
    infantry with night-vision goggles, and should a unit that has none
    see much less?
53. Only the sun gives light: a night at full moon is as dark as one at
    new moon, and clouds do not darken the day. The clock keeps one
    offset from UTC for its whole run, even across a change to or from
    summer time.

**Watching and recovery**

54. Are S12 and S13 a good starting point? Any number can change in
    `stats.toml`.
55. A unit that observes watches all around it alike. Should an order
    to observe name a direction or a place to watch, and see farther
    only there?
56. Only reorganizing brings strength back, a step every two hours,
    even to a broken unit: from broken and shaken to fresh and steady
    takes seven hours. Should strength come back only part of the way,
    or only with supplies or replacements, and should a broken unit be
    able to reorganize at all?
57. A unit that observes never rests, and one that moves or fights loses
    the step under way: a shaken unit that holds, but moves for ten
    minutes in every hour, never recovers. Should a step keep what it has
    built up?

## Not built yet

- Units that come back onto the map after leaving it, standing orders
  richer than one response, and the laws-of-war layer that fire near
  protected sites is noted for.
- Encrypted connections to the world server (`wss://`). Until then,
  serve a world only on a private network.
- Signed desktop builds, and releases of them: so far each build is a CI
  run's artifact, which macOS and Windows warn about.

## Before a pull request

Run these from the repository's top folder. The same checks run on every
pull request.

```sh
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo clippy -p olive-drab-viewer --target wasm32-unknown-unknown -- -D warnings
cargo test
```

The code is under the AGPL, version 3 or later. See
[LICENSING.md](../LICENSING.md).
