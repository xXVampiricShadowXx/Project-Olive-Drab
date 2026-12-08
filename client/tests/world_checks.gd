# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of what the client makes of the server's messages, with
## messages written here in the protocol's form
## (docs/reference/protocol.md), so they need no server; and of the seats
## the client keeps, and the words it shows.
extends RefCounted

## The seats file these checks write, and remove.
const SEATS := "user://check-world-seats.cfg"

var check: Callable


func _init(check_with: Callable) -> void:
	check = check_with


func run() -> void:
	_check_snapshot()
	_check_update()
	_check_clock()
	_check_routes()
	_check_times()
	_check_seat()
	_check_addresses()
	_check_seat_store()
	_check_words()


## A server that cannot be reached: the session gives up, and says why.
func check_unreachable(tree: SceneTree) -> void:
	var session := Session.new()
	tree.root.add_child(session)
	# A node added before the first frame is ready only after it.
	await tree.process_frame
	var heard := {"left": ""}
	session.left.connect(func(reason: String) -> void: heard.left = reason)
	# Nothing listens on port 1.
	session.join_with_invite("127.0.0.1:1", "QF7M-2KXD-9TWB", "")
	var give_up := Time.get_ticks_msec() + 10000
	while heard.left == "" and Time.get_ticks_msec() < give_up:
		await tree.process_frame
	check.call(heard.left.begins_with("Could not reach the server"), "a server out of reach says so: %s" % heard.left)
	check.call(not session.connected, "a session that never joined is not connected")
	session.queue_free()
	await tree.process_frame


func _snapshot() -> Dictionary:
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
				_unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}}),
				_unit("N2", {"status": "coming", "at": {"x": 0.0, "y": 0.0, "grid": "FE 0000 0000"}, "arrives": 34200}),
			],
			"enemies": [_enemy("enemy 1", 500.0, 600.0, 28850)],
			"holds": [{"holder": "nato", "contested": false}, {"holder": "russia", "contested": true}],
		},
		"log": [_entry(1, "public", "The world begins."), _entry(2, "nato", "Our units stand ready.")],
	}


func _unit(id: String, fields: Dictionary) -> Dictionary:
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


func _enemy(label: String, x: float, y: float, reported: int) -> Dictionary:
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


func _entry(seq: int, to: String, text: String) -> Dictionary:
	return {"seq": seq, "at": 28800 + seq, "time": "D1 08:00", "to": to, "text": text, "event": {"type": "report"}}


func _check_snapshot() -> void:
	var state := WorldState.new()
	check.call(not state.has_world(), "no world before the snapshot")
	state.take_snapshot(_snapshot(), 1000)
	check.call(state.has_world() and state.side_id() == "nato", "the snapshot gives the world and the side")
	check.call(state.units.size() == 2 and state.unit("N2").get("status") == "coming", "the snapshot gives the units")
	check.call(state.unit("N9").is_empty(), "a unit the side lacks is empty")
	check.call(state.enemy("enemy 1").get("x") == 500.0, "the snapshot gives the enemy reports")
	check.call(state.last_seq == 2 and state.entries.size() == 2, "the snapshot gives the log")
	check.call(state.hold_of(0) == {"holder": "own", "contested": false}, "the side holds the first objective")
	check.call(state.hold_of(1) == {"holder": "enemy", "contested": true}, "the enemy holds the second, contested")
	check.call(state.hold_of(7) == {"holder": "", "contested": false}, "an objective out of the list has no holder")


func _check_update() -> void:
	var state := WorldState.new()
	state.take_snapshot(_snapshot(), 1000)
	var moved := _unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}, "posture": "moving"})
	var changed := state.take_update(
		{
			"type": "update",
			"clock": {"now": 30060, "time": "D1 08:21", "ended": false},
			"light": "twilight",
			"units": [moved, _unit("N9", {"status": "on_map", "at": {"x": 1.0, "y": 2.0, "grid": "FE 0000 0000"}})],
			"enemies": [_enemy("enemy 1", 510.0, 600.0, 30050), _enemy("enemy 2", 700.0, 800.0, 30055)],
			"holds": [{"objective": 1, "holder": "nato", "contested": false}],
			"log": [_entry(3, "nato", "N1 moves."), _entry(5, "nato", "N1 arrives.")],
		},
		2000
	)
	check.call(changed.units == ["N1", "N9"], "an update says which units changed: %s" % [changed.units])
	check.call(state.unit("N1").posture == "moving" and state.units.size() == 3, "an update replaces a unit and adds a new one")
	check.call(state.units[0].id == "N1", "a changed unit keeps its place in the list")
	check.call(changed.enemies == ["enemy 1", "enemy 2"], "an update says which reports changed")
	check.call(state.enemy("enemy 1").x == 510.0 and state.enemies.size() == 2, "an update replaces a report and adds a new one")
	check.call(changed.holds == [1] and state.hold_of(1).holder == "own", "an update changes who holds an objective")
	check.call(changed.light and not changed.conditions and state.light == "twilight", "an update changes the light")
	check.call(changed.entries.size() == 2 and state.last_seq == 5, "an update adds to the log")
	check.call(state.lost_entries == 1, "a gap in the log's numbers counts as a lost entry")
	var again := state.take_update({"type": "update", "clock": {"now": 30070}, "log": [_entry(5, "nato", "N1 arrives.")]}, 2500)
	check.call(again.entries.is_empty() and state.entries.size() == 4, "an entry already held is not added again")
	check.call(again.units.is_empty() and not again.light, "an update with only the clock changes nothing else")
	# A seat taken again: its snapshot's log follows on from the last entry.
	var later := _snapshot()
	later.log = [_entry(6, "nato", "N9 holds.")]
	state.take_snapshot(later, 3000)
	check.call(state.entries.size() == 5 and state.last_seq == 6, "a new snapshot's log adds to the log held")
	check.call(state.units.size() == 2, "a new snapshot replaces the units")


func _check_clock() -> void:
	var state := WorldState.new()
	state.take_snapshot(_snapshot(), 1000)
	check.call(state.now(1000) == 30000.0, "the clock reads the snapshot's time when it comes")
	check.call(state.now(3000) == 30120.0, "the clock runs on at the world's speed: %f" % state.now(3000))
	check.call(state.now(1000000000) == 79200.0, "the clock stops at the world's end")
	state.take_update({"type": "update", "clock": {"now": 79200, "ended": true}}, 5000)
	check.call(state.now(9000) == 79200.0, "an ended world's clock stands still")
	# A world that has not begun: its clock stays at the start.
	var waiting := _snapshot()
	waiting.view.clock = {"now": 28800, "time": "D1 08:00", "ended": false}
	state = WorldState.new()
	state.take_snapshot(waiting, 1000)
	check.call(state.now(4000) == 28800.0, "a world at its start waits to be seen running")
	state.take_update({"type": "update", "clock": {"now": 28800}}, 6000)
	check.call(state.now(7000) == 28800.0, "a clock that stays put is not running")
	state.take_update({"type": "update", "clock": {"now": 28860}}, 7000)
	check.call(state.now(8000) == 28920.0, "a clock that moves runs on: %f" % state.now(8000))


func _check_routes() -> void:
	var points := [[100.0, 0.0, 0.0], [200.0, 100.0, 0.0], [300.0, 100.0, 100.0], [300.0, 120.0, 100.0]]
	check.call(WorldState.along(points, 50.0) == Vector2(0, 0), "before its route a unit is at the start")
	check.call(WorldState.along(points, 150.0) == Vector2(50, 0), "a unit goes along its route at an even pace")
	check.call(WorldState.along(points, 250.0) == Vector2(100, 50), "a unit turns at its route's bends")
	check.call(WorldState.along(points, 400.0) == Vector2(120, 100), "after its route a unit is at the end")
	var state := WorldState.new()
	var standing := _unit("N1", {"at": {"x": 7.0, "y": 8.0}})
	check.call(state.place_of(standing, 150.0) == Vector2(7, 8), "a unit with no route is where it stands")
	var moving := _unit("N1", {"at": {"x": 0.0, "y": 0.0}, "route": {"points": points}})
	check.call(state.place_of(moving, 150.0) == Vector2(50, 0), "a moving unit is along its route")


func _check_times() -> void:
	check.call(WorldState.time_text(29100.0) == "D1 08:05", "times read as people read them")
	check.call(WorldState.time_text(86400.0 + 3661.0, true) == "D2 01:01:01", "times give seconds when asked")


func _check_seat() -> void:
	var state := WorldState.new()
	state.seat = {"name": "A Company", "side": "nato", "units": []}
	check.call(state.commands("N7"), "a seat with no units of its own commands all of its side's")
	state.seat = {"name": "1st platoon", "side": "nato", "units": ["N1"]}
	check.call(state.commands("N1") and not state.commands("N2"), "a seat commands only its own units")


func _check_addresses() -> void:
	var cases := {
		"127.0.0.1": "ws://127.0.0.1:7820",
		" example.org:9000 ": "ws://example.org:9000",
		"wss://example.org": "wss://example.org:7820",
		"[::1]": "ws://[::1]:7820",
		"[::1]:9000": "ws://[::1]:9000",
		"ws://host/path": "ws://host:7820/path",
	}
	for typed: String in cases:
		var made := WorldLink.normalised(typed)
		check.call(made == cases[typed], "the address %s is %s, not %s" % [typed, cases[typed], made])


func _check_seat_store() -> void:
	DirAccess.remove_absolute(ProjectSettings.globalize_path(SEATS))
	var store := SeatStore.new(SEATS)
	check.call(store.seats().is_empty(), "no seats are kept at first")
	var seat := {"name": "A Company", "side": "nato", "units": []}
	store.remember("ws://127.0.0.1:7820", "token-1", seat, "A test", "Alex")
	check.call(store.token_for("ws://127.0.0.1:7820", "A Company") == "token-1", "a seat's token is kept")
	# Taken again with the token, the server gives no new one.
	store.remember("ws://127.0.0.1:7820", "", seat, "A test", "Alex")
	var kept := SeatStore.new(SEATS).seats()
	check.call(kept.size() == 1 and kept[0].token == "token-1", "the token stays when the seat is taken again")
	check.call(kept[0].world == "A test" and kept[0].side == "nato", "a seat keeps its world and side")
	store.forget(str(kept[0].key))
	check.call(SeatStore.new(SEATS).seats().is_empty(), "a seat can be forgotten")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(SEATS))


func _check_words() -> void:
	var state := WorldState.new()
	state.take_snapshot(_snapshot(), 1000)
	check.call(Describe.weather(state) == "Fair weather", "no conditions is fair weather")
	state.conditions = ["heavy_rain", "poor_visibility"]
	check.call(Describe.weather(state) == "Heavy rain, poor visibility", "the weather reads as words")
	check.call(Describe.light(state) == "Day", "the light reads as a word")
	var hold := {"response": "hold", "withdraw_at": "depleted", "withdraw_to": {"grid": "FE 5372 9802"}}
	check.call(
		Describe.on_contact(hold) == "On contact: hold; withdraw when depleted, to FE 5372 9802",
		"a standing instruction reads as words: %s" % Describe.on_contact(hold)
	)
	var away := {"response": "withdraw", "withdraw_to": {"grid": "FE 5367 9540"}}
	check.call(Describe.on_contact(away) == "On contact: withdraw to FE 5367 9540", "a withdrawal reads as words")
	var frame := {"west_m": 600000, "south_m": 5900000, "squares": [{"letters": "FE", "e0": 600000, "n0": 5900000}]}
	var unit := _unit("N1", {"status": "on_map", "kind": "tracked-carrier", "at": {"x": 100.0, "y": 200.0}, "contact": 3.0})
	var lines := Describe.unit(state, frame, unit, 30000.0)
	check.call(lines[0] == "N1, N1 platoon", "a unit's lines start with its id and name")
	check.call(lines[1].begins_with("Tracked carrier: fresh"), "a unit's kind reads as words: %s" % lines[1])
	check.call(lines[2] == "Holding at FE 0010 0020", "a unit's lines say where it is: %s" % lines[2])
	check.call("In contact (contact 3)" in lines, "a unit's lines say it is in contact")
	var coming := Describe.unit(state, frame, state.unit("N2"), 30000.0)
	check.call(coming[2] == "Comes onto the map at D1 09:30", "a coming unit says when it comes")
	var report := Describe.enemy(state.enemy("enemy 1"))
	check.call(report[0] == "Enemy 1" and report[1] == "Reported at D1 08:00:50, not moving", "a report reads as words: %s" % [report])
