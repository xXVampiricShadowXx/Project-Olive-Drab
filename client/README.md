# The desktop client

The desktop client is how people will play Olive Drab: a
[Godot](https://godotengine.org) project, written in GDScript. It only
shows the game and takes orders. Every rule, and the world itself, lives in
the Rust crates and the world server, which the
[game code guide](../crates/README.md) explains. Keeping the client thin
means another one could replace it without touching the game.

It starts a world for you to [play alone](#play-alone), against the other
side's script, or [joins one](#join-a-world) that somebody serves. Either
way, it shows the world as your side knows it: your units and your reports
of the enemy on the Sejny map, the contacts your units are in, who holds
each objective, the world's clock, and your side's log. From it you give
your units orders, and see what an order would do before you send it. What
needs you comes first, such as a contact in which your units wait for an
instruction, and once the world has ended, a summary says how it went. CI
builds the client for Windows, macOS and Linux, with the program that runs
worlds: [Play a Sejny day](../docs/play.md) says how to get a build and
play.

![The client in a Sejny day, mid-morning: NATO's units on the map as blue symbols, three of them in contact with orange frames, objectives in blue where NATO holds them and red where Russia does, a card for each of the two contacts down the left, the clock, light and weather across the top, and NATO's units and log down the right](../docs/images/client-world.jpg)

## Run it

You need [Rust](https://rustup.rs) and **Godot 4.7.2**, the standard
build rather than the .NET one:
[download it](https://godotengine.org/download/archive/4.7.2-stable/).
The client is built and checked with 4.7.2.

1. From the repository's top folder, write the map for the client:

   ```sh
   cargo run -p olive-drab -- client-map
   ```

   It reads the Sejny map in `data/map/sejny/` and writes `cover.png`,
   `relief.png` and `map.json` to `client/map/sejny/`. Git ignores that
   folder, so run the command again after the map or the export changes.
   Without it, the client says it has no map.
2. Start Godot, choose **Import**, and pick `client/project.godot`.
3. Press **F5**, or the play button at the top right, to run it.

It opens on its first screen, over the map, with its window as big as the
screen allows. There you start a day to play alone, or join a world. **Look
at the map alone** shows the map without a world. **Display** sets [how big
the text is](#text-size-and-full-screen), and whether the client takes the
whole screen.

## Play alone

Under **Play alone**, choose a side, NATO or Russia, and press **Start a
new day**. The client has the `olive-drab` program make a world and serve
it to this computer only, and takes the seat in it: from there on, it is a
world like any other. From source, the program is the one you built last,
in `target/release` or `target/debug`. Step 1 above builds it.

The world waits at 08:00 while you look around and give your first orders.
**Start the clock**, at the top, begins it. From then on it runs in real
time, and nothing stops it.

The **guide** is a card at the top left of the map. It says what your side
is there to do, then takes you through a first order: pick a unit, say
where it goes and what it does on contact, and send it. Each step gives
way to the next once you have done it, and **Skip** goes past one. The
guide opens by itself until you close it or come to its end, also in a
world that somebody else serves. After that, the **Guide** button at the
top opens it, and a new world of your own only shows you its mission and
how to start its clock.

![A new Sejny day for NATO, waiting at 08:00: the button that starts the clock beside the time at the top, the guide's first card, with the mission, at the top left, and NATO's units on the map and in the list on the right, with the times at which three more of them come](../docs/images/client-start.jpg)

**Leave**, or closing the client, has the program save the world and stop.
The world's clock runs on all the same, so the program catches the world
up when you go on with it. The first screen lists your worlds, and says
how long each still runs:

- **Go on** takes you back to one.
- **Look back** opens one whose day is over.
- **Go on anyway** comes up when another version of the program made the
  world, and yours makes something else of what has happened in it. The
  world's past is then as your version has it.
- **Remove** puts one in the system's trash.

They are in the `solo` folder among the game's own files, which Godot
keeps here:

| System | Folder |
|---|---|
| Windows | `%APPDATA%\Godot\app_userdata\Olive Drab` |
| macOS | `~/Library/Application Support/Godot/app_userdata/Olive Drab` |
| Linux | `~/.local/share/godot/app_userdata/Olive Drab` |

Each is a world's folder, as
[Run a world live](../crates/README.md#run-a-world-live) describes it, with
a note of the client's own, `client.cfg`. The program's side of it is in
[Run a world for one player](../crates/README.md#run-a-world-for-one-player).

Started from a terminal with `-- --solo nato`, or `-- --solo russia`, after
Godot's own options, the client starts a new day at once.

## Join a world

A world's host serves it with `olive-drab world serve` and gives each
player an invite code, as
[Serve a world](../crates/README.md#serve-a-world) shows. To try it on
your own computer, serve a Sejny day from the repository's top folder:

```sh
cargo run -p olive-drab -- world new data/scenarios/sejny-day.toml worlds/sejny --script russia
cargo run -p olive-drab -- world invite worlds/sejny nato
cargo run -p olive-drab -- world serve worlds/sejny
```

The second command prints an invite code, such as `QF7M-2KXD-9TWB`. In
the client, write the server's address, `127.0.0.1` for your own
computer, and the code, and press **Join**. The address takes the usual
port, 7820, unless it names another, such as `100.64.0.7:7900`.

The server gives the client a token for the seat, which the client keeps
on your computer, among the game's own files. The first screen lists the
seats you have taken, so you can take one again with **Take it again**,
after the invite code has been used. If the connection drops, the client
takes the seat again by itself. **Leave** leaves the world, which runs on
without you.

Started from a terminal with `-- --server 127.0.0.1 --invite QF7M-2KXD-9TWB`
after Godot's own options, and `--name Alex` if you like, the client
joins at once.

## Give orders

Pick one of your units, on the map or in the list, and the orders panel
opens beside the list. An order goes to the server only when you send
it.

- **Carry on** lets the unit go on with what it is doing, and changes only
  its instructions, which the rest of the panel gives.
- **Move**: right-click the map where the unit should go. Shift +
  right-click adds a place to pass on the way, so a few clicks draw its
  path.
- **Hold** keeps the unit where it is, ready to fight. **Observe** keeps
  it there watching, so that it sees farther, but it does not recover.
  **Reorganize** keeps it there to get its readiness and strength back
  sooner, but it sees only half as far.
- **Leave** takes it off the map for good, by one of your side's ways.
- **On contact** is what the unit does when it meets the enemy: hold,
  probe, attack, prepare, stay in reserve, commit or withdraw. The panel
  says what the one you choose means. **Withdraw** can add a limit:
  withdraw instead once its strength falls to pressured or depleted. A
  broken unit always withdraws. **Withdraw to** picks where on the map;
  without a place, it withdraws to the safest one it finds.
- **Afterwards** is what becomes of a move once a contact that stopped it
  is over. Unless you say, the unit decides: it goes on if it was
  attacking, or if no enemy your side knows of is near the rest of its
  way, and stays otherwise. You can have it go on whatever enemy is near,
  or stay and wait for your orders.
- **Take at least** makes a move deliberate: it takes at least that
  long. **Intent** says what the order is for, in your words.

While you write an order, the panel says what it would do, as far as your
side knows:

- how far the unit would go, and when it would get there, by the world's
  clock and in your own time;
- the roads and the ground on its way, and where it would cross water;
- the enemy units it would pass near, where your side last reported them;
- for an order to stand, when it would have its readiness and strength
  back if nothing disturbs it;
- the objectives it would stand on, and whether it could take them;
- where it would fall back to from there if it had to, and why there.

The map draws the way as a yellow dashed line, with the time the unit
would get there, and the way it would fall back as an orange one. The
server works all this out from what your side knows, so an enemy nobody
has seen can still upset it. Nothing happens in the world until you send
the order.

Press **Send order**, or Enter. The panel says when the server took the
order, and under what name, such as `N1-3`, and the log says what the unit
does. When the server refuses an order, the panel and the log say why.

An order replaces the unit's last one, with its instructions, so each new
order starts from the instructions the unit has. An order for a unit in
contact starts as **Carry on**, which is how you answer a contact: the new
instructions count from the next exchange, and a move that waits for the
contact to end still waits. **Hold** ends such a move, and the unit holds
where it stands. Any other order waits until the contact ends, but its
instructions count from the next exchange too.

![The orders panel at the foot of the map, writing a move for NATO's 1st platoon: a yellow dashed line from the platoon by way of a place to pass to where it goes, with the time it would get there, an orange one from there to where it would fall back to, and the panel's account of the way, the enemy near it, and the platoon's instructions](../docs/images/client-orders.jpg)

## Contacts and alerts

Down the top left of the map is a card for each contact your side's units
are in, for as long as it lasts. It says:

- when the next exchange comes, and counts down to it;
- each of your units in it, how worn it is, and its instruction. One
  without an instruction needs it by the next exchange: without one, it
  gets the default response, and the card says what it did last time;
- the enemy units you know to be in it: how old each report is, how far to
  trust it now, and where it puts the enemy;
- the last exchange: which side had the edge, what it did to each of your
  units, and why one that had to withdraw found no way out. Point at it to
  see the dice;
- your units near the contact that are not in it, and why. Point at them
  to read what brings a unit into a contact.

A card has an orange edge while one of your units in the contact waits for
an instruction, and a quiet one otherwise. Click a unit on it to pick that
unit. **Show** picks one that needs you, and shows the whole contact on
the map. **–** folds the card to its first lines.

Alerts are in the same list:

- **Order came back**: an order the unit could not carry out, such as a
  move to a place it cannot reach.
- **Waits for orders**: a contact ended the unit's move. The alert says
  where it was going and why it stays, such as an enemy near the rest of
  its way, and goes once the unit has its next order.
- **Objective lost**, **taken** or **contested**. A contested one says
  what your units on it are doing, and why they don't take it.

**Show** picks the unit, or shows the objective, on the map, and **×**
puts the alert away.

What needs you comes first: the contacts that wait for an instruction, the
soonest at the top; then the alerts; then the other contacts. When your
units meet the enemy without an instruction, or one waits for orders,
while the client's window is not in front, the taskbar or dock flashes.

## When the world ends

A card over the map sums up how the world went for your side:

- the result, and why;
- how many objectives of each tier each side holds, and what your side kept
  of its strength. What the enemy kept shows only when one side won, since
  otherwise your side can't know it;
- the objectives that changed hands, and when;
- each of your units: how it is at the end, the contacts and exchanges it
  was in, the strength it lost, and how far it moved.

**×** or Esc closes it, and the **Summary** button at the top opens it
again. The map, the contacts, your units and the log stay as they were at
the end, for you to look at, but a world that has ended takes no more
orders. Whoever joins it later sees the summary first.

![The summary of a Sejny day that neither side won, over the map: how many objectives of each tier each side holds, the strength NATO kept, the objectives that changed hands and when, and how each of NATO's units came through the day](../docs/images/client-summary.jpg)

## Controls

See [Send playtest feedback](../docs/play.md#send-playtest-feedback) for
what a report includes and how to send it privately.

| To | Do this |
|---|---|
| Mark a moment for a report | Press F8. The last three marks stay on this computer until shared. |
| Report a problem or share an idea | Choose **Feedback** at the top of the map |
| Share the result alone | Choose **Share playtest** on the summary, then **Send result** |
| Pan | Drag with the left or the middle mouse button, or use the arrow keys |
| Zoom | Turn the mouse wheel, or pinch a touchpad: the point under the pointer stays put. `+` and `-` zoom on the middle of the screen. |
| See the whole map again | Press `Home` |
| See what a marker or a unit is | Point at it, or at a unit in the list |
| Pick a unit | Click it on the map, or in the list on the right |
| See a unit close up | Double-click it in the list |
| Move the picked unit | Right-click the map where it should go |
| Add a place to pass on the way | Shift + right-click |
| Send the order | Press Enter, or **Send order** |
| Start the order again | Press Esc |
| Close the summary of a world that has ended | Press Esc |
| Take the whole screen, or give it back | Press F11 or Alt + Enter, or Ctrl + Cmd + F on macOS |
| Make the text bigger or smaller | Ctrl with `+` or `-`, or Cmd on macOS. With `0`, it follows the screen again. |

The bottom left shows a scale bar and the grid reference under the
pointer, to 10 m, such as `FE 5374 9773`.

![The client zoomed in on the centre of Sejny, at about a metre a pixel: streets, buildings, the river Marycha, objectives, and the name, kind and grid reference of the county office under the pointer](../docs/images/client-map-town.jpg)

### Text size and full screen

The text, and everything else over the map, is as big as your system sets
its screen's scale: a screen at 150% shows the client at 150%.
**Display**, at the top right, sets another size, from 100% to 300%, as
far as the window has room for its panels, and takes the whole screen. The
client keeps both choices on your computer.

## What a world shows

- Your side's units are blue rectangles, with what kind of unit it is inside:
  a cross for infantry, an oval for tanks, both for infantry in tracked
  carriers, with wheels for wheeled carriers, and a line on two wheels for a
  truck column. Each is where it is now, and moves along its route between
  the server's messages. A faded one has not come onto the map yet, and lies
  under those that have. A pulsing orange frame means the unit is in
  contact; a small square in its corner shows its strength once it is no
  longer fresh, from yellow to red. A ring round the picked one shows how
  far its weapons reach.
- A moving unit's route is a dashed line, from where it is to where it
  goes. The order you are writing shows as a yellow one, along the way the
  unit would take, with the time it would get there. An orange one goes to
  where the unit would fall back to if it had to, and an orange ring is
  the place you picked for it to withdraw to.
- Your reports of the enemy are red diamonds, numbered as your side
  numbers them, such as `enemy 3`. A side never learns which unit it saw.
  Around each, close enough in, is the square the report puts it in: 10 m
  when confirmed, 100 m when reported, 1 km when only suspected. A report
  fades as it gets old, and says how old it is beside it, close enough in
  or while the enemy unit is in a contact.
- Red dashed lines join the units in a contact to the enemy they fight,
  with the contact's number over them.
- Objectives are blue where your side holds them, red where the enemy
  does, and grey where nobody does. A ring half blue and half red means
  it is contested: units of both sides stand on it. Point at one to see
  who holds it, whether it is contested, and why your units on it don't
  take it, if they don't: tanks can't, nor can a unit still in a contact.
- Across the top: the world and your seat, the world's clock, the light
  and the weather, and how the connection stands. Until the world begins,
  the clock says when it does, or that it waits for its host. In a world
  that runs faster than real time, it says how fast, and a time still to
  come also says how long that is for you.
- Down the right: your side's units, a card for the picked one, and your
  side's log as it comes. The list says which units are in contact, and
  which wait for orders. The card shows the steps of strength, readiness
  and position the unit has left, what it is doing, its instruction for
  contact, an order of its that waits and what would become of it, whether
  a contact ended its last one and why, when it recovers or what keeps it
  from recovering, and the nearest report of the enemy beside how far its
  own weapons reach.
- The log tells what happens in plain words, with an exchange and what it
  did to each of your units in one entry. **Details** over it shows
  every entry as the engine keeps it instead: the dice, the orders' names,
  how long a report counts, and each step of an exchange. Contact reports
  are orange; what both sides read is grey-blue. The buttons under
  **Details** show part of the log: what it says of the picked unit,
  contacts, objectives, orders, or sightings of the enemy.
- Down the top left: the guide, while it is open, then
  [the contacts and the alerts](#contacts-and-alerts).
  At the foot of the map, beside the list: the orders panel, while one of
  your units is picked.

![Close in on Sejny in a world: NATO's 1st platoon in contact, a red dashed line from it to the diamond of enemy 4 just south of it, what NATO knows of enemy 4 beside the pointer, and the supply column's truck symbol to the north](../docs/images/client-world-town.jpg)

## How the map looks

- The ground is the map's land cover, a colour for each kind, shaded by
  its relief as if lit from the north-west. Lakes, woods and built-up
  ground are part of it.
- Roads are wider the bigger they are. Tracks, cycleways and footpaths
  are thin, and some are dashed. Bridges are dark under the road; fords
  are rings.
- Objectives are circles, bigger for the more important: red for
  primary, orange for secondary and yellow for tertiary, on the map
  alone. Protected sites, such as churches and schools, are violet
  squares.
- Hedges, walls and other barriers, and the outlines of buildings, show
  only close up. Ditches show from part way in.

The colours follow the map builder's preview, `data/map/sejny/preview.svg`.

## What's in here

```text
project.godot              the Godot project
export_presets.cfg         how Godot exports it for Windows, macOS and Linux
main.tscn                  the main screen
icon.svg                   the client's icon
scripts/
  main.gd                  the main screen: the map, the first screen, and a world over the map
  map/
    map_data.gd            reads the files client-map writes
    map_view.gd            the map's layers: the ground, buildings and lines
    map_layer.gd           one layer of lines, drawn again only when the scale changes a lot
    map_style.gd           colours and widths
    map_camera.gd          panning and zooming
    map_overlay.gd         names, markers and who holds them, grid labels, the scale bar, the credit
    world_overlay.gd       units, routes, enemy reports and contacts, and what is under the pointer
    unit_symbol.gd         how units and enemy reports are drawn
    grid_ref.gd            grid references, from the map's frame
  net/
    world_link.gd          the connection to a world server: the protocol's messages
    seat_store.gd          the seats this computer has taken, with their tokens
    local_world.gd         a world to play alone, which the olive-drab program runs
    solo_worlds.gd         the worlds played alone on this computer
  world/
    session.gd             taking a seat, keeping it, and taking it again when the connection drops
    world_state.gd         what the side knows, from the snapshot and each update; the clock and routes between them
    describe.gd            what the side knows, in words
    contact_words.gd       what it knows of a contact, in words
    order_draft.gd         the order the player is writing, put into the protocol's form
    preview_words.gd       what that order would do, in words
    alerts.gd              what the player should not miss, picked from the log
    log_filter.gd          the parts of the log the player can ask for
  ui/
    join_screen.gd         the first screen: play alone, or join a world
    solo_panel.gd          playing alone, on that screen
    top_bar.gd             the bar across the top
    side_panel.gd          the units, the picked unit's card and the log, down the right
    unit_card.gd           how the picked unit stands
    step_marks.gd          the squares that show a unit's steps of strength and such
    situation_list.gd      the guide, the contacts and the alerts, down the top left
    guide_card.gd          the guide there
    contact_card.gd        a contact's card there
    alert_row.gd           an alert there
    orders_panel.gd        the orders panel
    summary_card.gd        how the world went, once it has ended
    display_settings.gd    the text's size and full screen, kept on this computer
    display_menu.gd        the button and menu that set them
    tip.gd                 the panel by the pointer that says what is under it
    look.gd                the panels' text sizes, colours and theme
shaders/
  ground.gdshader          the land cover shaded by the relief
tests/
  run_tests.gd             runs the checks
  map_checks.gd            the map, and the main screen
  world_checks.gd          what the client makes of the server's messages, and the orders and alerts it makes
  screen_checks.gd         the text's size, the map's edges, the mouse and the keyboard, and the panels in a made-up world
  messages.gd              the messages made up for those checks
  solo_checks.gd           playing alone, with the olive-drab program
  live_checks.gd           joining a world a server serves
  tools.gd                 what several of the checks use
  strict.gd                makes GDScript's warnings errors, for the checks
addons/pack_maps/          the editor plugin that puts the maps into each export
packaging/
  notices.gd               writes the license notices of Godot, for the desktop builds
  crate_notices.sh         writes the license notices of the Rust crates, for the desktop builds
map/                       the maps client-map writes, which Git ignores
```

The `.uid` files beside the scripts are Godot's: it uses them to find a
script after it moves. Keep each with its script.

## Check it

CI runs these checks on every pull request. To run them yourself, export
the map as above, then, from the repository's top folder, where `godot` is
the Godot 4.7.2 program:

```sh
godot --headless --path client --import
godot --headless --path client --script res://tests/strict.gd
godot --headless --path client --script res://tests/run_tests.gd
```

The first imports the project. The second writes `client/override.cfg`,
which makes each warning Godot shows by default an error, so that a
warning fails the checks; Git ignores that file, and you can delete it
afterwards. The third reads the map, checks what the client works out from
it against what the Rust side wrote, such as each objective's grid
reference, checks what it makes of messages in the protocol's form, then
runs the main screen for a moment, zooms and pans it, and presses its keys
and buttons. Then it plays alone, in a world that it has the `olive-drab`
program make and run: it gives a first order by the guide's steps, starts
the clock, leaves, and goes on with the world. It fails if a check fails
or anything logs an error or a warning.

The third also joins a served world when two environment variables name
one: `OLIVE_DRAB_TEST_SERVER`, its address, and `OLIVE_DRAB_TEST_INVITE`,
an invite code for a seat. It asks what an order would do and gives it,
and checks that the unit goes where the client said, by the way the server
said. New instructions for that unit have to leave its move be, and
another order has to be refused. It takes in every update until the world
ends, asks at each what one more order would do, and checks that what it
holds hangs together, such as that every unit in a contact has that
contact. Then it takes the seat again from the start of the log to
check that what it built up is what a fresh snapshot gives. Last, it joins
with the main screen, which shows how the day went, and sends an order,
which the ended world refuses. CI serves a Sejny day for it, which begins
once the client has its seat and runs at an hour of world time each
second; to do the same, see the last step of
[the client's workflow](../.github/workflows/client.yml).

## Desktop builds

[The desktop builds workflow](../.github/workflows/builds.yml) packages
the client for Windows, macOS and Linux, on every pull request and every
change to `main`. Each package holds the client, exported with Godot
4.7.2's export templates; the `olive-drab` program, built on that system;
the `data` folder it plays; [Play a Sejny day](../docs/play.md) as its
README; and the licenses, with the notices of Godot and of the Rust
crates the program is built from. The macOS client and program run on
both kinds of Mac, and carry an ad-hoc signature, since nothing signs
them yet. Then each package is checked on its own system: its program
serves a Sejny day, and its client, with no window, joins it with an
invite code, then starts a day of its own to play alone. A system whose
program could not be built gets no package, and the others still get
theirs.

To export the client yourself, write the map as above, install the
export templates for 4.7.2 from Godot's **Editor** menu, **Manage Export
Templates**, and export from **Project**, **Export**, with the presets in
`export_presets.cfg`. Or, from the repository's top folder:

```sh
godot --headless --path client --export-release Windows "$PWD/build/windows/Olive Drab.exe"
```

with `Linux` and `build/linux/Olive Drab.x86_64`, or `macOS` and
`build/macos/Olive Drab.app`, for the others. The presets export to
`build/` in the top folder, outside the project, which Git ignores. The
maps sit in a folder that Godot's editor skips, so the project's own
editor plugin, in `addons/pack_maps/`, puts them into each export, where
the client finds them as it does in the project. A built client also reads
maps from a `map` folder beside its program. Exports leave out `tests/`,
`packaging/` and `addons/`, which only Godot's editor and the builds use.

## Rules for the client's code

- GDScript only: no C#, no GDExtension, and no plugins but the
  project's own editor plugin, which puts the maps into exports.
- No game logic. The client draws what the world server and the map's
  files give it, and sends orders. Where it would need a rule, the answer
  belongs in Rust.
- Give every variable, argument and return a type where GDScript can
  check it, and leave no warnings.
- Places come from the server and the map's files as metres east and
  north of the map's south-west corner. The client draws in metres too,
  with north up: `MapData.to_world` and `to_map` turn one into the other.
- Start every script with `# SPDX-License-Identifier: AGPL-3.0-or-later`,
  and every shader with the same line after `//`. The client's code is
  under the AGPL like the rest of the game's code; see
  [LICENSING.md](../LICENSING.md).
