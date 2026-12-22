# The world server's protocol

A world server runs one Olive Drab world for its players. Each player has
a **seat**: a place in the world on one side, NATO or Russia, for good.
A client, such as the planned Godot client, connects to the server, takes
a seat, then receives what its side knows as the world runs, and sends
orders for its units. This page describes the messages between them, for
anyone writing a client. The Rust types are in
[crates/server/src/protocol.rs](../../crates/server/src/protocol.rs).

All game logic stays on the server. A client shows what it is told and
sends orders: it never works out who sees whom, where a unit can go, what
an order would do, why a unit is not in a fight, or what a grid reference
means, and it never needs to.

## Messages

The client connects to the server by WebSocket, at the address the host
gives, such as `ws://100.64.0.7:7820`: 7820 is the port a server uses
unless its host picks another. Every message, both ways, is one JSON
object in one text frame, with a `type` that says what it is.

A session goes:

1. The client sends `hello`. The server answers `welcome`, or `refused`
   if it does not speak the client's version.
2. The client sends `join`, with an invite code the first time, then with
   the token the server gave in return. The server answers `seated`, then
   a `snapshot`: everything the seat's side knows now.
3. From then on, the server sends an `update` whenever the side's view
   changes, and at least every few seconds to keep the clock right. The
   client sends `order` whenever it likes, and gets `order_taken` or
   `order_refused` for each. It can ask first what an order would do, with
   `preview`, and gets `preview` or `preview_refused`.

```text
client  {"type":"hello","protocol":1,"client":"my-client 0.1"}
server  {"type":"welcome","protocol":1,"server":"olive-drab 0.1.0","world":"Sejny, a whole day","takes":["after_contact","instruct","preview"]}
client  {"type":"join","invite":"QF7M-2KXD-9TWB","player":"Alex"}
server  {"type":"seated","seat":{"name":"A Company","side":"nato","units":["N1","N2","N3"]},"token":"…"}
server  {"type":"snapshot", …}
server  {"type":"update","clock":{"now":29100,"time":"D1 08:05","ended":false,"begun":true},"units":[…]}
client  {"type":"preview","ref":1,"order":{"unit":"N1","action":"move","to":"FE 5371 9758"}}
server  {"type":"preview","ref":1,"preview":{"starts":"now","from":{…},"route":{…},"there":false,"fall_back":{…}}}
client  {"type":"order","ref":2,"order":{"unit":"N1","action":"move","to":"FE 5371 9758"}}
server  {"type":"order_taken","ref":2,"order":"N1-1"}
```

The server answers a message it cannot read, or one out of turn, with
`refused`, and closes the connection. So it does for a client that has
not sent `hello` and `join` within ten seconds of connecting, and for a
message over 64 KiB. One connection holds a seat at a time: when another
takes it, with the seat's token, the older one gets `refused` and is
closed. A seat may send 20 orders at once, then 10 a second; an order
beyond that gets `order_refused`. It may ask for 10 previews at once, then
5 a second; a question beyond that gets `preview_refused`.

### Versions

`hello` carries the protocol version the client speaks, today `1`. A
change that an older client would misread comes with a new version, and
the server says in `refused` which versions it speaks. Adding a field
that a client can pass over is not such a change, so a client should
ignore fields it does not know.

The server ignores nothing: it cannot read a message with a type or a field
it does not know, and closes the connection. So `welcome` lists, in `takes`,
what the server takes beyond what version 1 began with, and a client sends
none of it to a server that doesn't list it:

| `takes` | What it means |
|---|---|
| `after_contact` | An order may have an `after_contact`. |
| `instruct` | An order's `action` may be `instruct`. |
| `preview` | The client may send `preview`. |

## From the client

| `type` | Fields | What it does |
|---|---|---|
| `hello` | `protocol`, `client` | The first message: the version the client speaks, and what it is, such as `my-client 0.1`. |
| `join` | `invite` or `token`; `player`, `log_after` | Takes a seat. `invite` is an invite code from the host, which works once. `token` is what `seated` gave in return, which takes the seat again on any later connection. `player` is the player's name, for the host's list of seats. `log_after` is the number of the last log entry the client already has, so that the snapshot's log starts after it: 0, the default, for all of it. |
| `order` | `ref`, `order` | An order for one of the seat's units. `ref` is any number the client picks, and the answer repeats it. |
| `preview` | `ref`, `order` | Asks what an order would do, without giving it: see [Previews](#previews). |

An order has these fields, as a scenario's orders do (see
[Write a scenario](../../crates/README.md#write-a-scenario)):

| Field | What it says |
|---|---|
| `unit` | The unit, by its id, such as `N1`. |
| `action` | `move`, `hold`, `observe`, `reorganize`, `leave` or `instruct`. An order to `instruct` changes only the unit's instructions, `on_contact` and `after_contact`: the unit goes on with what it is doing, and an order that waits for its contact to end goes on waiting. |
| `to` | For `move`: where to, as a grid reference such as `FE 5371 9758`. |
| `by` | For `leave`: the name of one of the side's ways off the map. |
| `via` | Grid references to pass on the way, in order. |
| `at_least_minutes` | A deliberate move: it takes at least this long. |
| `purpose` | The commander's intent, in words. |
| `on_contact` | The unit's standing instruction for contact: `response`, one of `hold`, `probe`, `attack`, `prepare`, `reserve`, `commit` or `withdraw`; then, if wanted, `withdraw_at`, a strength (`pressured`, `depleted` or `broken`) at which it withdraws instead, and `withdraw_to`, a grid reference to withdraw to. |
| `after_contact` | For `move`, `leave` and `instruct`: what becomes of the unit's move once a contact that paused it is over. `go_on` has the move go on, whatever enemy is near its way. `wait` closes it, and the unit waits for its next order. Without this field the engine decides, as the [game code guide](../../crates/README.md#sight-and-contact-placeholders) says under S9. |

The server names each order itself, such as `N1-3`, so an order may not
carry an `id`. An order for a unit in contact waits until the contact
ends, but its `on_contact` instruction applies at once: that is how a
seat answers a contact. Only an order to `hold` doesn't wait, unless the
unit is falling back. Every order replaces the instructions of the one
before it, `instruct` too, so an order without an `on_contact` leaves the
unit with none.

## From the server

| `type` | Fields | What it says |
|---|---|---|
| `welcome` | `protocol`, `server`, `world`, `takes` | The server speaks the client's version. `world` is the world's name, and `takes` is what the server takes beyond what the version began with: see [Versions](#versions). |
| `refused` | `reason` | The server goes no further with this connection, and says why, in words. It closes the connection after this, with the same reason in the close frame: under the close code 1001 (going away) when the server stops, so that the client may try again later, and 1008 (policy violation) otherwise. A client may get the close frame without the `refused` ahead of it, when both arrive together. |
| `seated` | `seat`, `token` | The client has a seat: its `name`, its `side`, and the `units` it commands, empty for every unit of its side. `token` comes only when an invite code claimed the seat: keep it, since the invite code works only once. |
| `snapshot` | `world`, `side`, `objectives`, `protected`, `kinds`, `rules`, `view`, `log` | Everything the seat's side knows now. |
| `update` | `clock`, and what changed | What changed for the side since the snapshot or the last update. |
| `order_taken` | `ref`, `order` | The order with this `ref` was taken, under this name. What it does comes in the log. |
| `order_refused` | `ref`, `reason` | The order with this `ref` was refused, and nothing changed. |
| `preview` | `ref`, `preview` | What the order asked about under this `ref` would do: see [Previews](#previews). |
| `preview_refused` | `ref`, `reason` | There is no preview under this `ref`: the order would be refused, for this reason, or a newer question took its place. |

### Snapshot

| Field | What it holds |
|---|---|
| `world` | `name`; `map`, the terrain map's name; `start` and `end`, the scenario's start and end; `speed`, world seconds to each real second, 1 for a live world; and `frame`, where the map lies on the grid. |
| `side` | The seat's own side: `side`; `name`, such as `NATO battle group in Sejny`; `mission`, what the side is there to do, in words, if the scenario says; and `ways`, its ways on and off the map, each with a `name` and the places it runs `from` and `to`. |
| `objectives` | The map's objectives, each with a `name`, a `kind` such as `police`, a `tier` (`primary`, `secondary` or `tertiary`) and where it is, `at`. Their order is fixed: `view.holds` and an update's `holds` refer to them by their place in this list, from 0. |
| `protected` | The map's protected sites, such as churches and schools, in the same form, with the tier `protected`. |
| `kinds` | The types of the side's own units, and what each can do: a unit's `kind` names one. |
| `rules` | The rules' numbers that a player plans by. |
| `view` | What the side knows that changes as the world runs. |
| `log` | The side's log entries after the client's `log_after`. |

`frame` gives the map's `width_m` and `height_m`, the UTM easting
`west_m` and northing `south_m` of its south-west corner, its grid zone
and band, `zone_band`, such as `34U`, and `squares`: the two letters of
each 100 km square the map touches, with the easting `e0` and northing
`n0` of that square's south-west corner. That is enough to write the grid
reference of any point on the map, such as the one under the pointer.

A **type** of unit, in `kinds`, has:

| Field | What it holds |
|---|---|
| `id`, `name` | Such as `infantry`, and `infantry platoon on foot`. |
| `moves` | `foot`, `wheeled`, `tracked` or `boat`. |
| `water` | The water it crosses away from bridges and fords: `none`, `rivers` or `rivers_and_lakes`. |
| `sight_m` | How far it sees a vehicle platoon that moves in the open by day, in clear weather. |
| `weapon_m` | How far its weapons reach: 0 for a type with none. |
| `footprint_m` | The width of ground it covers. |
| `holds_ground` | Whether it can take and hold objectives. |

`rules` are placeholders from the rules files, and will change, so a
client should say these numbers rather than any of its own:

| Field | What it holds |
|---|---|
| `hold_m` | How near an objective a unit takes or holds it. |
| `fall_back_m` | How far a unit falls back when it gives ground or withdraws. A move that a contact paused doesn't go on either when the rest of its route passes this near an enemy unit, unless its order says to go on. |
| `exchange_minutes`, `close_exchange_minutes` | The time from one exchange of a contact to the next, and the same at close quarters. |
| `lull_s` | How long a contact goes on with nobody in it engaged, in seconds. |
| `stale_after_minutes` | The age at which a report loses a step of confidence, and each time as long again another. |
| `observing`, `reorganizing` | How many times as far a unit sees while it observes, and while it reorganizes, as while it holds. |
| `holding_minutes`, `reorganizing_minutes`, `strength_minutes` | The time to a step of readiness for a unit that holds, and for one that reorganizes, and to a step of strength for one that is steady and reorganizes. |

### View

| Field | What it holds |
|---|---|
| `clock` | `now`, the world's time; `time`, the same as people read it, such as `D1 08:30` or `D1 08:30:15`; `ended`, true once nothing more will happen in the world; `begun`, false while the world waits at its start; and `begins_in_s`, how many real seconds are left until it begins. A world that has not begun and has no `begins_in_s` waits for its host to begin it. |
| `light` | `day`, `twilight` or `night`. |
| `conditions` | The weather in force: `heavy_rain`, `poor_visibility`, both or neither. |
| `units` | The side's own units, in the scenario's order. |
| `enemies` | The side's latest report of each enemy unit it has seen. |
| `holds` | Who holds each objective, in the order of the snapshot's `objectives`: its `holder`, `nato` or `russia`; `contested`, true while units of both sides stand on it; and the side's own `units` standing on it, if there are any. |
| `contacts` | The open contacts the side's units are in, by number. |
| `summary` | How the world went for the side. Only once it has ended. |

Once the world has ended, nothing in it is still to come: a unit then has no
`recovery`, a waiting order no `outlook`, and an open contact no
`next_exchange`.

Each of a hold's `units` has the `unit`'s id and, if it can't take the
objective as it is, why, as `cannot_take`: `holds_no_ground` when its type
can't, `broken`, or `fighting` while it is in a contact.

A **unit** has:

| Field | What it holds |
|---|---|
| `id`, `name`, `kind` | Such as `N1`, `1st platoon` and `infantry`. |
| `status` | `on_map`; `coming`, not on the map yet; or `left`, gone off the map for good. |
| `at` | Where it stands. While it moves, where it set off from. |
| `route` | Only while it moves: the `order` it carries out, where the move ends (`to`), when it gets there (`arrives`), and `points`, each point where the route starts, bends or changes pace, as `[time, x, y]`. Between two points the unit moves in a straight line at an even pace, so its place at any moment lies between the points either side of that moment. |
| `strength` | `fresh`, `pressured`, `depleted` or `broken`. |
| `readiness` | `steady`, `recovering` or `shaken`. |
| `preparation` | `unprepared`, `ready` or `fortified`. |
| `posture` | `holding`, `moving`, `probing`, `attacking`, `withdrawing`, `reorganizing` or `observing`. |
| `stance` | What it does while it stands still out of contact: `hold`, `observe` or `reorganize`. |
| `contact` | The number of the contact it is in, if it is in one. |
| `on_contact` | Its standing instruction for contact, as an order gives it, with `withdraw_to` as a place. |
| `after_contact` | What becomes of a move of its that a contact pauses, `go_on` or `wait`, if its order says. |
| `waiting` | Its order that waits to start: for its contact to end, for it to get where it is falling back to, or for the time the contact cost it to pass. It has the `order`'s name, its `action`, and where it goes (`to`) or the way it leaves by (`by`); `paused`, true for a move that the contact interrupted; `owes_s`, the seconds the contact cost it so far; `starts`, when it starts, once only those hold it up; and `outlook`, what would become of it if the contact ended now, unless it simply starts. |
| `interrupted` | What became of the last order that a contact held up: the `order`'s name, its `action`, and where it was to go (`to`) or the way it was to leave by (`by`); when that was settled (`at`); and the fields of an outlook. It stays until the unit's next order, `instruct` aside, or until a move that went on is done. |
| `recovery` | What it can count on to recover, while it has something to: `steps`, each step to come if nothing disturbs its rest, with when it is due (`at`) and the `readiness` and `strength` it then has; `held_up`, what keeps it from recovering, or from recovering more after those steps: `contact`, `moving`, `waiting` for an order to start, `observing` or `holding`, which brings back no strength; and `ends_first`, true when the world ends before its next step. |
| `arrives` | While it is `coming`: when it comes onto the map. |
| `left` | Once it has `left`: when (`at`), and by which way (`way`). |

An **outlook**, what becomes of an order that a contact holds up, has:

| Field | What it holds |
|---|---|
| `goes_on` | Whether the order goes on, rather than close. A unit whose order closes holds where it is, and waits for its next order. |
| `cause` | Why. An order goes on when its unit was `told_to_go_on` or was `attacking`, when no enemy unit its side knows of is near the rest of its way (`way_clear`), or when the move was at its end already (`there`). It closes when its unit was `told_to_wait`, is `broken`, `probed` instead of moving, was `beaten_off` as it attacked, `gave_ground` or `withdrew`, or when an enemy unit is near the rest of its way (`near_enemy`). |
| `why` | The same in words, such as `its order says to wait`. |

While the unit is in the contact, its outlook goes by its side's own
reports of the enemy, and changes with them.

An **enemy** report has:

| Field | What it holds |
|---|---|
| `label` | The side's own name for that enemy unit, such as `enemy 3`. A side never learns which unit it is. |
| `x`, `y` | The middle of the square the report puts it in. |
| `square_m` | The square's side: 10 m when the report is confirmed, 100 m when reported, 1,000 m when suspected. |
| `grid` | The report's grid reference, as precise as the square, such as `FE 537 952`. |
| `sight` | How sure the report was when it was made: `confirmed`, `reported` or `suspected`. |
| `now` | How sure it is now: a report loses a step as it ages, down to `none` (see the [sight and contact placeholders](../../crates/README.md#sight-and-contact-placeholders)). |
| `source` | Who saw it and how, such as `N1, 640 m to the south-east`, or `contact 3` for a report from the fighting. |
| `reported` | When it was made. |
| `moving` | Whether the enemy was moving then. |
| `in_view` | Whether any of the side's units has seen it within the last minute. |

An open **contact** has:

| Field | What it holds |
|---|---|
| `id` | Its number. The side's units whose `contact` this is are in it. |
| `opened` | When it began. |
| `next_exchange` | When its next exchange comes. Absent while an exchange that is due waits for units in the contact to be within reach of each other again, and once the world has ended. |
| `enemies` | The labels of the enemy units the side takes to be in it: those it was told of when a unit of its own came into the contact, or those its units fought at the last exchange. |
| `last` | Its last exchange, once there was one: its `number` in the contact, when it came (`at`), and the dice, `nato_roll` and `russia_roll`; `edge`, the `side` that had the edge and whether it was `clear`, absent when neither had it; and the side's own `units` in it, each with the `unit`'s id, its `response`, in `effects` what came of it, a step at a time, in `plain` what it did and what came of it, in plain words that follow its name, such as `gave ground with losses: now depleted`, and in `no_way_out`, for a unit that was to fall back and stayed, why it found nowhere to go, as far as its side knows. |
| `near` | The side's units near it that are not in it, each with the `unit`'s id, the nearest `enemy` unit in it by the side's reports, and what keeps them `apart`: the unit is `broken` or `unarmed`, the enemy is `out_of_reach` of its weapons, or within reach but `unseen` by it, or `unsure`, only suspected. |

The **summary** of a world that has ended has:

| Field | What it holds |
|---|---|
| `result` | The result on the objectives. Absent where none are in play. |
| `kept` | What the side kept of its strength, in `points`, and the most it could have (`of`): 3 for each unit that is fresh, 2 when pressured, 1 when depleted and none when broken. Absent where units don't fight. |
| `enemy_kept` | The same of the enemy, only when one side won: the public log compares the two sides then. |
| `units` | What each of the side's units went through, in the order of the view's `units`: the `unit`'s id; the `contacts` it fought in, and the `exchanges` it was in; the steps of strength it `lost`, and those it got back (`regained`); and how far it moved on the map (`moved_m`). |

Its **result** has:

| Field | What it holds |
|---|---|
| `finish` | `won` or `lost`, for the side; `drawn`, when a primary objective is contested; or `undecided`, when none is and neither side holds them all. |
| `title` | The same in a few words, such as `Your side won`. |
| `why` | Why, in a sentence or two. |
| `conditions` | What came of the secondary conditions, a sentence each. |
| `tiers` | Of each `tier`, primary first: how many objectives there are (`total`), how many the side `held` at the end and how many the `enemy` did, and how many of them were `contested`. |
| `changed` | The objectives that changed hands: the `objective`'s place in the snapshot's `objectives`, and when it did (`how`), such as `lost at 12:06, taken back at 17:07`. |

### Update

An update always has the `clock`. Then it has only what changed: `light`
and `conditions` when they changed; `units` and `enemies`, each in full,
to replace the one with the same `id` or `label`, or to add a new enemy
report; `holds`, each with its `objective`'s place in the list and
everything it now has; `contacts`, the whole new list once anything in it
changed; `summary`, once, when the world ends; and `log`, the new entries.
A client that takes in each update this way holds the same view as a fresh
snapshot would give it.

Between updates, the world's time runs on at `speed` world seconds to
each real second, until `end`. Before the world has begun, its time stands
still at `start`. It takes orders then too, which count from its start.

### Log entries

| Field | What it holds |
|---|---|
| `seq` | Its number in the side's own log, from 1. The side's entries are numbered one after another, so a gap means a lost entry. |
| `at`, `time` | When it happened. |
| `to` | `public`, for both sides, or the side's own, `nato` or `russia`. |
| `text` | What happened, in the engine's own words, with the dice and the orders' names. |
| `plain` | The same in plain words for a player, from their side's own point of view. Empty when another entry of the same moment tells it: an exchange's entry says what each of the side's units did in it and what came of that. A server from before this field leaves it out. |
| `event` | The same as data: an object whose `type` names what happened, with that event's fields. For example, a `contact_report` lists the side's own units in a contact, what it knows of the enemy there, when the next exchange comes, and in `awaiting` the units that still need an instruction for it. |

The [game code guide](../../crates/README.md#read-a-run) describes the
log, and [olive-drab-sim's log](../../crates/sim/src/field/log.rs) lists
every event and its fields.

## Previews

A client can ask what an order would do before it gives it. It sends
`preview` with the order, as it would send `order`. The server works the
answer out as it would carry the order out, by what the seat's side knows
at that moment, and nothing in the world changes. A long route can take it
a second or two. The answer holds for that moment only: the world runs on,
and the enemy may be elsewhere than the side's reports put it.

A client may ask again as the player changes the order. The server answers
the questions of one connection in turn, but of those still waiting it
answers only the newest: the others get `preview_refused`.

| Field | What it holds |
|---|---|
| `starts` | `now`; `after_contact`, once the unit's contact ends; or `once_back`, once the unit is where it is falling back to, and then `starts_at` says when. |
| `from` | Where the unit sets off from, or stands. |
| `comes_back` | Why the order would come back, if it would: the server takes such an order, but the unit can't carry it out. |
| `route` | The move the unit would make, for an order that has it go somewhere. |
| `there` | True for a move to where the unit already is, or as near as it can get. |
| `short_by_m` | How far from where the order sends it the unit ends, when it can get no nearer. |
| `objectives` | The objectives it would stand on then, each by its place in the snapshot's `objectives`. |
| `cannot_take` | Why it couldn't take them, if it couldn't: `holds_no_ground` or `broken`. |
| `fall_back` | Where it would fall back to if it had to: from where it stands while it is in a contact, and otherwise from where the order takes it. |
| `recovery` | For an order to hold, observe or reorganize, what the unit could count on to recover by it, as a unit's own `recovery` says it. Absent when it has nothing to recover, and while it is in a contact that it isn't falling back from, since nobody knows when that ends. |

A preview's `route` has where the move ends (`to`), its `length_m`, how long
it takes (`takes_s`), and its `points`, as a unit's route has them but with
seconds since the unit sets off; the `ground` it mostly covers and the
`crossings` it makes over rivers and lakes, in words; and in `passes` each
`enemy` unit it passes within `fall_back_m` of, by the side's own label, and
how near (`m`), where the side's reports put it.

Its `fall_back` has the place it goes `from`; where `to`, and the `points` of
the way there, unless nowhere is safe; and `why` it goes there, or why
nowhere is safe, in words.

## Times and places

A time is a number of seconds since 00:00 on Day 1 of the scenario, so
`29100` is `D1 08:05`. A day is 86,400 seconds.

A field that ends in `_m` is a distance in metres. A place is metres east
(`x`) and north (`y`) of the map's south-west corner, to the decimetre.
Where a message gives a place for people to read, it gives its grid
reference too, to 10 m, without the zone and band inside one map, such as
`FE 5374 9773`.

## What a seat never gets

A seat receives what its side may know, and nothing else: its own units
and what they can do, its own log, its picture of the enemy, the contacts
its units are in, who holds the objectives, the weather and the light, and
previews worked out from no more than that. It never receives the enemy's
units, their names, callsigns, orders or ways, who saw whom, the dice's
seed, or the game master's record. The
[game code guide](../../crates/README.md#what-a-side-may-know) explains
how the server keeps to this, and how it is tested.
