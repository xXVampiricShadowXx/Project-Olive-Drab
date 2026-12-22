# SPDX-License-Identifier: AGPL-3.0-or-later
## Messages made up for the checks, in the protocol's form
## (docs/reference/protocol.md): a small world NATO's seat might be sent,
## and parts of one.
extends RefCounted

## A frame for grid references: the map's south-west corner at the
## south-west corner of the 100 km square FE.
const FRAME := {"west_m": 600000, "south_m": 5900000, "squares": [{"letters": "FE", "e0": 600000, "n0": 5900000}]}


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
		},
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
	}


## A log entry with a line of text.
static func entry(seq: int, to: String, text: String) -> Dictionary:
	return {"seq": seq, "at": 28800 + seq, "time": "D1 08:00", "to": to, "text": text, "event": {"type": "report"}}


## A log entry for NATO that says what happened, at 08:20 or so.
static func event_entry(seq: int, event: Dictionary, text := "") -> Dictionary:
	return {"seq": seq, "at": 30000 + seq, "time": "D1 08:20", "to": "nato", "text": text, "event": event}
