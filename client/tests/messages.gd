# SPDX-License-Identifier: AGPL-3.0-or-later
## Messages made up for the checks, in the protocol's form
## (docs/reference/protocol.md): a small world NATO's seat might be sent,
## and parts of one.
extends RefCounted

## A frame for grid references: the map's south-west corner at the
## south-west corner of the 100 km square FE.
const FRAME := {"west_m": 600000, "south_m": 5900000, "squares": [{"letters": "FE", "e0": 600000, "n0": 5900000}]}


## What a server that takes everything this client sends says it takes.
const TAKES := ["after_contact", "instruct", "preview"]
## The types of the units made up here, and the numbers in the rules.
const KINDS := [
	{
		"id": "infantry", "name": "infantry platoon on foot", "moves": "foot", "water": "none", "sight_m": 1500.0,
		"weapon_m": 600.0, "footprint_m": 100.0, "holds_ground": true,
	},
	{
		"id": "tank", "name": "tank platoon", "moves": "tracked", "water": "none", "sight_m": 3000.0, "weapon_m": 2000.0,
		"footprint_m": 200.0, "holds_ground": false,
	},
	{
		"id": "truck", "name": "truck column", "moves": "wheeled", "water": "none", "sight_m": 1000.0, "weapon_m": 0.0,
		"footprint_m": 150.0, "holds_ground": false,
	},
]
const RULES := {
	"hold_m": 100.0,
	"fall_back_m": 500.0,
	"exchange_minutes": 30,
	"close_exchange_minutes": 15,
	"lull_s": 60.0,
	"stale_after_minutes": 30,
	"observing": 1.5,
	"reorganizing": 0.5,
	"holding_minutes": 60,
	"reorganizing_minutes": 30,
	"strength_minutes": 120,
}


## A world at a minute each second, at 08:20 on its first day: N1 is on
## the map, N2 comes at 09:30, and NATO has one report of the enemy.
static func snapshot() -> Dictionary:
	return {
		"type": "snapshot",
		"world": {"name": "A test", "map": "Sejny", "start": 28800, "end": 79200, "speed": 60, "frame": {}},
		"side": {"side": "nato", "name": "NATO battle group", "ways": []},
		"objectives": [
			{"name": "Town hall", "kind": "town hall", "tier": "primary", "at": {"x": 10.0, "y": 20.0, "grid": "FE 0001 0002"}},
			{"name": "Bridge", "kind": "bridge", "tier": "secondary", "at": {"x": 30.0, "y": 40.0, "grid": "FE 0003 0004"}},
		],
		"protected": [],
		"view": {
			"clock": {"now": 30000, "time": "D1 08:20", "ended": false},
			"light": "day",
			"conditions": [],
			"units": [
				unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}}),
				unit("N2", {"status": "coming", "at": {"x": 0.0, "y": 0.0, "grid": "FE 0000 0000"}, "arrives": 34200}),
			],
			"enemies": [enemy("enemy 1", 500.0, 600.0, 28850)],
			"holds": [{"holder": "nato", "contested": false}, {"holder": "russia", "contested": true}],
			"contacts": [],
		},
		"kinds": KINDS,
		"rules": RULES,
		"log": [entry(1, "public", "The world begins."), entry(2, "nato", "Our units stand ready.")],
	}


static func unit(id: String, fields: Dictionary) -> Dictionary:
	var made := {
		"id": id,
		"name": "%s platoon" % id,
		"kind": "infantry",
		"strength": "fresh",
		"readiness": "steady",
		"preparation": "unprepared",
		"posture": "holding",
		"stance": "hold",
	}
	made.merge(fields, true)
	return made


## An open contact with enemy 1, before its first exchange at 08:25.
static func contact(id: int, fields := {}) -> Dictionary:
	var made := {"id": id, "opened": 29700, "next_exchange": 30300, "enemies": ["enemy 1"]}
	made.merge(fields, true)
	return made


static func enemy(label: String, x: float, y: float, reported: int) -> Dictionary:
	return {
		"label": label,
		"x": x,
		"y": y,
		"square_m": 100,
		"grid": "FE 005 006",
		"sight": "reported",
		"now": "reported",
		"reported": reported,
		"moving": false,
		"in_view": true,
		"source": "N1, 570 m to the north-east",
	}


## What the server would say a move to the Bridge does, for N1 in
## [method snapshot]'s world: 2.4 km past enemy 1, in 38 min 20 s.
static func preview(fields := {}) -> Dictionary:
	var made := {
		"starts": "now",
		"from": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"},
		"route": {
			"to": {"x": 30.0, "y": 40.0, "grid": "FE 0003 0004"},
			"length_m": 2410.0,
			"takes_s": 2300,
			"points": [[0.0, 100.0, 200.0], [1500.0, 900.0, 900.0], [2300.0, 30.0, 40.0]],
			"ground": "2.1 km on road 653",
			"crossings": ["crosses the Marycha by the bridge on road 653"],
			"passes": [{"enemy": "enemy 1", "m": 320.0}],
		},
		"there": false,
		"objectives": [1],
		"fall_back": {
			"from": {"x": 30.0, "y": 40.0, "grid": "FE 0003 0004"},
			"to": {"x": 10.0, "y": 540.0, "grid": "FE 0001 0054"},
			"points": [[0.0, 30.0, 40.0], [500.0, 10.0, 540.0]],
			"why": "away from enemy 1, to cover in woodland",
		},
	}
	made.merge(fields, true)
	return made


## How the server would sum up the day of [method snapshot]'s world, once
## it has ended.
static func summary() -> Dictionary:
	return {
		"result": {
			"finish": "won",
			"title": "Your side won",
			"why": "It holds every primary objective, and none is contested.",
			"conditions": ["Your side kept 67% of its strength and the enemy 17%: it won and preserved its force."],
			"tiers": [
				{"tier": "primary", "total": 1, "held": 1, "enemy": 0, "contested": 0},
				{"tier": "secondary", "total": 1, "held": 0, "enemy": 1, "contested": 1},
			],
			"changed": [{"objective": 1, "how": "taken at 09:10, lost at 12:06"}],
		},
		"kept": {"points": 4, "of": 6},
		"enemy_kept": {"points": 1, "of": 6},
		"units": [
			{"unit": "N1", "contacts": 2, "exchanges": 3, "lost": 2, "regained": 1, "moved_m": 1240},
			{"unit": "N2", "contacts": 0, "exchanges": 0, "lost": 0, "regained": 0, "moved_m": 0},
		],
	}


## A log entry with a line of text.
static func entry(seq: int, to: String, text: String) -> Dictionary:
	return {"seq": seq, "at": 28800 + seq, "time": "D1 08:00", "to": to, "text": text, "event": {"type": "report"}}


## A log entry for NATO that says what happened, at 08:20 or so.
static func event_entry(seq: int, event: Dictionary, text := "") -> Dictionary:
	return {"seq": seq, "at": 30000 + seq, "time": "D1 08:20", "to": "nato", "text": text, "event": event}


## A log entry for NATO that a server also gives in plain words: none,
## when another entry tells it.
static func plain_entry(seq: int, event: Dictionary, text: String, plain: String) -> Dictionary:
	return event_entry(seq, event, text).merged({"plain": plain})
