# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of what the client makes of the server's messages, with
## messages made up in the protocol's form, so they need no server; of the
## orders it writes, the alerts it raises and the log's filters; and of
## the seats the client keeps, and the words it shows.
extends RefCounted

const Messages := preload("res://tests/messages.gd")
const FRAME := Messages.FRAME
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
	_check_card_words()
	_check_contacts()
	_check_objective_words()
	_check_drafts()
	_check_alerts()
	_check_log_filter()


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


## The orders panel: what it sends, and what it says of the answer.
func check_orders_panel(tree: SceneTree) -> void:
	var panel := OrdersPanel.new()
	tree.root.add_child(panel)
	await tree.process_frame
	var state := WorldState.new()
	var snapshot := Messages.snapshot()
	snapshot.side.ways = [{"name": "Polna east", "from": {"x": 0.0, "y": 0.0, "grid": ""}, "to": {"x": 0.0, "y": 0.0, "grid": ""}}]
	state.take_snapshot(snapshot, 1000)
	state.seat = {"name": "1st platoon", "side": "nato", "units": ["N1"]}
	var sent: Array[Dictionary] = []
	panel.send_requested.connect(func(order: Dictionary) -> void: sent.append(order))
	panel.show_unit(state, FRAME, "N9")
	check.call(not panel.visible, "the orders panel hides for a unit the side lacks")
	state.seat.units = ["N2"]
	panel.show_unit(state, FRAME, "N1")
	check.call(not panel.visible, "the orders panel hides for a unit another seat commands")
	panel.show_unit(state, FRAME, "N2")
	check.call(panel.visible and not panel.place(Vector2(1234.5, 6789.1)), "a unit not on the map yet takes no orders")
	state.seat.units = []
	panel.show_unit(state, FRAME, "N1")
	check.call(panel.visible and panel.draft.unit == "N1" and panel.draft.action == "", "the panel starts a new order for the picked unit")
	panel.send()
	check.call(sent.is_empty(), "an order with nothing to do is not sent")
	check.call(panel.place(Vector2(1234.5, 6789.1)), "a right-click on the map moves the unit there")
	panel.show_unit(state, FRAME, "N1")
	check.call(panel.draft.action == "move", "the unit picked again keeps the order being written")
	panel.send()
	check.call(sent.size() == 1 and sent[0] == {"unit": "N1", "action": "move", "to": "FE 0123 0678"}, "the panel sends the order: %s" % [sent])
	panel.sent(7)
	check.call(panel.status_text().begins_with("Sent."), "the panel says the order went")
	check.call(panel.take_answer(9, true, "N1-9") == "", "an answer to no order sent from here is let be")
	check.call(panel.take_answer(7, true, "N1-1") == "N1", "the answer is for the unit's order")
	check.call(panel.status_text().begins_with("Order N1-1 taken at 08:"), "the panel says the order was taken, and when: %s" % panel.status_text())
	check.call(panel.draft.action == "", "a taken order makes room for the next")
	panel.place(Vector2(1234.5, 6789.1))
	panel.send()
	panel.sent(8)
	panel.take_answer(8, false, "the scenario ended at D1 22:00")
	check.call(panel.status_text() == "Refused: The scenario ended at D1 22:00.", "the panel says why an order was refused: %s" % panel.status_text())
	check.call(panel.draft.action == "move", "a refused order is kept, to put right")
	panel.send()
	panel.sent(0)
	check.call(panel.status_text().begins_with("Not sent"), "an order with no seat held is not sent, and the panel says so")
	panel.draft.response = "withdraw"
	panel.picking_withdraw = true
	check.call(panel.pick(Vector2(10.0, 20.0)) and not panel.picking_withdraw, "a click on the map sets where it withdraws to")
	panel.send()
	check.call(
		sent[sent.size() - 1].on_contact == {"response": "withdraw", "withdraw_to": "FE 0001 0002"},
		"the order carries its instruction for contact: %s" % [sent[sent.size() - 1]]
	)
	panel.cancel()
	check.call(panel.draft.action == "" and panel.draft.response == "", "Esc starts the order again")
	panel.queue_free()
	await tree.process_frame


func _check_snapshot() -> void:
	var state := WorldState.new()
	check.call(not state.has_world(), "no world before the snapshot")
	state.take_snapshot(Messages.snapshot(), 1000)
	check.call(state.has_world() and state.side_id() == "nato", "the snapshot gives the world and the side")
	check.call(state.units.size() == 2 and state.unit("N2").get("status") == "coming", "the snapshot gives the units")
	check.call(state.unit("N9").is_empty(), "a unit the side lacks is empty")
	check.call(state.enemy("enemy 1").get("x") == 500.0, "the snapshot gives the enemy reports")
	check.call(state.last_seq == 2 and state.entries.size() == 2, "the snapshot gives the log")
	check.call(state.hold_of(0) == {"holder": "own", "contested": false, "units": []}, "the side holds the first objective")
	check.call(state.hold_of(1) == {"holder": "enemy", "contested": true, "units": []}, "the enemy holds the second, contested")
	check.call(state.hold_of(7) == {"holder": "", "contested": false, "units": []}, "an objective out of the list has no holder")
	check.call(state.contacts.is_empty(), "no contacts are open")
	check.call(state.kind_of(state.unit("N1")).get("weapon_m") == 600.0, "the snapshot says what the side's types can do")
	check.call(state.rules.get("fall_back_m") == 500.0, "the snapshot gives the rules' numbers")


func _check_update() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	var moved := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}, "posture": "moving"})
	var changed := state.take_update(
		{
			"type": "update",
			"clock": {"now": 30060, "time": "D1 08:21", "ended": false},
			"light": "twilight",
			"units": [moved, Messages.unit("N9", {"status": "on_map", "at": {"x": 1.0, "y": 2.0, "grid": "FE 0000 0000"}})],
			"enemies": [Messages.enemy("enemy 1", 510.0, 600.0, 30050), Messages.enemy("enemy 2", 700.0, 800.0, 30055)],
			"holds": [{"objective": 1, "holder": "nato", "contested": false}],
			"log": [Messages.entry(3, "nato", "N1 moves."), Messages.entry(5, "nato", "N1 arrives.")],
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
	check.call(not changed.contacts, "an update without contacts leaves them be")
	var standing := [{"unit": "N1", "cannot_take": "fighting"}]
	changed = state.take_update(
		{
			"type": "update",
			"clock": {"now": 30065},
			"holds": [{"objective": 0, "holder": "nato", "contested": true, "units": standing}],
			"contacts": [Messages.contact(3), Messages.contact(4)],
		},
		2200
	)
	check.call(changed.contacts and state.contacts.size() == 2 and state.contact(4).get("id") == 4, "an update replaces the contacts")
	check.call(state.contact(5).is_empty(), "a contact that isn't open is empty")
	check.call(state.holds[0] == {"holder": "nato", "contested": true, "units": standing}, "an update says which units stand on an objective: %s" % state.holds[0])
	state.take_update({"type": "update", "clock": {"now": 30068}, "contacts": []}, 2300)
	check.call(state.contacts.is_empty(), "a contact that is over goes")
	var again := state.take_update({"type": "update", "clock": {"now": 30070}, "log": [Messages.entry(5, "nato", "N1 arrives.")]}, 2500)
	check.call(again.entries.is_empty() and state.entries.size() == 4, "an entry already held is not added again")
	check.call(again.units.is_empty() and not again.light, "an update with only the clock changes nothing else")
	# A seat taken again: its snapshot's log follows on from the last entry.
	var later := Messages.snapshot()
	later.log = [Messages.entry(6, "nato", "N9 holds.")]
	state.take_snapshot(later, 3000)
	check.call(state.entries.size() == 5 and state.last_seq == 6, "a new snapshot's log adds to the log held")
	check.call(state.units.size() == 2, "a new snapshot replaces the units")


func _check_clock() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	check.call(state.now(1000) == 30000.0, "the clock reads the snapshot's time when it comes")
	check.call(state.now(3000) == 30120.0, "the clock runs on at the world's speed: %f" % state.now(3000))
	check.call(state.now(1000000000) == 79200.0, "the clock stops at the world's end")
	state.take_update({"type": "update", "clock": {"now": 79200, "ended": true}}, 5000)
	check.call(state.now(9000) == 79200.0, "an ended world's clock stands still")
	# A world that has not begun: its clock stays at the start.
	var waiting := Messages.snapshot()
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
	var standing := Messages.unit("N1", {"at": {"x": 7.0, "y": 8.0}})
	check.call(state.place_of(standing, 150.0) == Vector2(7, 8), "a unit with no route is where it stands")
	var moving := Messages.unit("N1", {"at": {"x": 0.0, "y": 0.0}, "route": {"points": points}})
	check.call(state.place_of(moving, 150.0) == Vector2(50, 0), "a moving unit is along its route")


func _check_times() -> void:
	check.call(WorldState.time_text(29100.0) == "D1 08:05", "times read as people read them")
	check.call(WorldState.time_text(86400.0 + 3661.0, true) == "D2 01:01:01", "times give seconds when asked")
	check.call(WorldState.clock_text(30615.0, 30000.0) == "08:30:15", "a time today reads as a clock shows it")
	check.call(WorldState.clock_text(86400.0 + 3661.0, 30000.0, false) == "D2 01:01", "a time on another day says which")
	for t: float in [0.0, 30615.0, 86399.0, 86400.0, 200000.0]:
		check.call(WorldState.read_time(WorldState.time_text(t, true)) == t, "a time the server wrote reads back: %s" % WorldState.time_text(t, true))
	check.call(WorldState.read_time("D1 08:30") == 30600.0, "a time without seconds reads too")
	for wrong: String in ["", "08:30", "D1", "soon"]:
		check.call(WorldState.read_time(wrong) == -1.0, "'%s' is not a time" % wrong)
	var spans := {
		0.0: "0 s", 41.7: "42 s", 60.0: "1 min", 380.0: "6 min 20 s", 599.6: "10 min", 600.0: "10 min", 1650.0: "27 min",
		3599.0: "59 min", 3900.0: "1 h 05 min", 50400.0: "14 h 00 min",
	}
	for seconds: float in spans:
		check.call(WorldState.span_text(seconds) == spans[seconds], "%s s is %s, not %s" % [seconds, spans[seconds], WorldState.span_text(seconds)])
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	check.call(state.until_text(30380.0, 30000.0) == "in 6 min 20 s (6 s for you)", "a time to come says how long that is for the player")
	state.world.speed = 1
	check.call(state.until_text(30380.0, 30000.0) == "in 6 min 20 s", "at real time, it need not: %s" % state.until_text(30380.0, 30000.0))
	check.call(state.until_text(30000.0, 30000.0) == "now", "a time that has come is now")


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
	state.take_snapshot(Messages.snapshot(), 1000)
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
	var unit := Messages.unit("N1", {"status": "on_map", "kind": "tracked-carrier", "at": {"x": 100.0, "y": 200.0}, "contact": 3.0})
	var lines := Describe.unit(state, FRAME, unit, 30000.0)
	check.call(lines[0] == "N1, N1 platoon", "a unit's lines start with its id and name")
	check.call(lines[1].begins_with("Tracked carrier: fresh"), "a unit's kind reads as words: %s" % lines[1])
	check.call(lines[2] == "Holding at FE 0010 0020", "a unit's lines say where it is: %s" % lines[2])
	check.call("In contact 3" in lines, "a unit's lines say it is in contact")
	unit.route = {"points": [[29000.0, 0.0, 0.0], [30600.0, 100.0, 200.0]], "to": {"grid": "FE 0010 0020"}, "arrives": 30600}
	lines = Describe.unit(state, FRAME, unit, 30000.0)
	check.call(lines[3] == "Going to FE 0010 0020", "a moving unit's lines say where it goes: %s" % lines[3])
	check.call(lines[4] == "There at 08:30:00, in 10 min (10 s for you)", "and when it gets there, to the second: %s" % lines[4])
	var coming := Describe.unit(state, FRAME, state.unit("N2"), 30000.0)
	check.call(
		coming[2] == "Comes onto the map at 09:30, in 1 h 10 min (1 min 10 s for you)", "a coming unit says when it comes: %s" % coming[2]
	)
	var report := Describe.enemy(state.enemy("enemy 1"), 30000.0)
	check.call(report[0] == "Enemy 1" and report[1] == "Reported at 08:00:50, not moving", "a report reads as words: %s" % [report])
	check.call(report[2] == "From N1, 570 m to the north-east", "a report says who made it: %s" % report[2])
	check.call(report[3] == "In view now", "a report says when the enemy is in view: %s" % report[3])
	var old := Messages.enemy("enemy 2", 500.0, 600.0, 28850)
	old.merge({"in_view": false, "now": "suspected"}, true)
	report = Describe.enemy(old, 30000.0)
	check.call(report[3] == "19 min old: now suspected", "a report says how old it is, and how far to trust it: %s" % report[3])
	old.now = "none"
	report = Describe.enemy(old, 100000.0)
	check.call(report[1] == "Reported at D1 08:00:50, not moving", "a report from another day says which: %s" % report[1])
	check.call(report[3] == "19 h 45 min old: now too old to go by", "a report can be too old: %s" % report[3])


## Distances and directions, and what a unit's card says of its recovery
## and the order that waits.
func _check_card_words() -> void:
	var distances := {
		[4.0, 10.0]: "0 m", [644.0, 10.0]: "640 m", [996.0, 10.0]: "1 km", [1940.0, 10.0]: "1.9 km", [2000.0, 10.0]: "2 km",
		[640.0, 100.0]: "about 600 m", [60.0, 100.0]: "less than 100 m", [1260.0, 1000.0]: "about 1.5 km", [700.0, 1000.0]: "less than 1 km",
	}
	for case: Array in distances:
		var said := Describe.distance(case[0], case[1])
		check.call(said == distances[case], "%s m known to %s m is %s, not %s" % [case[0], case[1], distances[case], said])
	var ways := {
		Vector2(0, 5): "north", Vector2(5, 5): "north-east", Vector2(5, 0): "east", Vector2(3, -9): "south", Vector2(-5, -5): "south-west",
		Vector2(-9, 1): "west", Vector2(-4, 5): "north-west",
	}
	for way: Vector2 in ways:
		check.call(Describe.direction(Vector2.ZERO, way) == ways[way], "%s lies to the %s, not %s" % [way, ways[way], Describe.direction(Vector2.ZERO, way)])
	check.call(
		Look.unbroken("in 6 min 20 s, at FE 5372 9802, 1.9 km away on D1 08:30") == "in 6\u00a0min\u00a020\u00a0s, at FE\u00a05372\u00a09802, 1.9\u00a0km away on D1\u00a008:30",
		"times, places and distances stay on one line: %s" % Look.unbroken("in 6 min 20 s, at FE 5372 9802, 1.9 km away on D1 08:30")
	)
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	var worn := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0}, "strength": "pressured", "readiness": "shaken"})
	check.call(Describe.recovery(state, worn, 30000.0) == "", "a unit with no outlook says nothing of recovery")
	worn.recovery = {
		"steps": [
			{"at": 31800, "readiness": "recovering", "strength": "pressured"},
			{"at": 33600, "readiness": "steady", "strength": "pressured"},
			{"at": 40800, "readiness": "steady", "strength": "fresh"},
		]
	}
	check.call(
		Describe.recovery(state, worn, 30000.0) == "Recovers undisturbed: recovering at 08:50, in 30 min (30 s for you); steady at 09:20; fresh at 11:20",
		"a unit's recovery says what comes back, and when: %s" % Describe.recovery(state, worn, 30000.0)
	)
	worn.recovery = {"steps": [{"at": 33600, "readiness": "recovering", "strength": "pressured"}], "held_up": "holding"}
	check.call(
		Describe.recovery(state, worn, 30000.0).ends_with("Its strength comes back only while it reorganizes"),
		"and what won't come back by holding: %s" % Describe.recovery(state, worn, 30000.0)
	)
	worn.recovery = {"steps": [], "held_up": "contact"}
	check.call(Describe.recovery(state, worn, 30000.0) == "It doesn't recover while in contact", "and what keeps it from recovering")
	check.call(Describe.waiting(state, worn, 30000.0) == "", "a unit with no order waiting says nothing of one")
	worn.contact = 3
	worn.waiting = {"order": "N1-2", "action": "move", "to": {"grid": "FE 0100 0200"}, "paused": true, "owes_s": 900}
	check.call(
		Describe.waiting(state, worn, 30000.0)
		== "Waits to go on: move to FE 0100 0200, once its contact is over and 15 min more have passed, the time the contact cost it",
		"a paused move says what it waits for: %s" % Describe.waiting(state, worn, 30000.0)
	)
	worn.erase("contact")
	worn.waiting = {"order": "N1-3", "action": "leave", "by": "Polna east", "paused": false, "owes_s": 900, "starts": 30900}
	check.call(
		Describe.waiting(state, worn, 30000.0)
		== "Waits to carry out its order: leave the map by Polna east, at 08:35:00, in 15 min (15 s for you): the contact cost it time",
		"an order that waits says when it starts: %s" % Describe.waiting(state, worn, 30000.0)
	)
	check.call(
		Describe.nearest(state, worn, 30000.0) == "Nearest report: enemy 1, about 600 m north-east, in view now",
		"a unit's nearest report of the enemy: %s" % Describe.nearest(state, worn, 30000.0)
	)
	(state.enemies[0] as Dictionary).now = "none"
	check.call(Describe.nearest(state, worn, 30000.0).begins_with("No report"), "a report too old to go by isn't one")


## What a contact's card says.
func _check_contacts() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	state.seat = {"name": "1st platoon", "side": "nato", "units": ["N1"]}
	var first := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0}, "contact": 3.0, "strength": "pressured", "readiness": "shaken"})
	var third := Messages.unit("N3", {"status": "on_map", "at": {"x": 0.0, "y": 0.0}, "contact": 3.0})
	var contact := Messages.contact(3, {"enemies": ["enemy 1", "enemy 2", "enemy 7"]})
	var old := Messages.enemy("enemy 2", 100.0, -1300.0, 28850)
	old.merge({"in_view": false, "now": "suspected", "square_m": 1000}, true)
	state.take_update({"type": "update", "clock": {"now": 30060}, "units": [first, third], "enemies": [old], "contacts": [contact]}, 2000)
	check.call(state.awaiting(3) == (["N1"] as Array[String]), "a contact waits on the seat's own units: %s" % [state.awaiting(3)])
	check.call(state.units_in(3).size() == 2 and state.units_in(4).is_empty(), "a contact has the units whose contact it is")
	check.call(
		ContactWords.next(state, contact, 30060.0) == "Next exchange in 4 min (4 s for you), at 08:25:00",
		"a contact counts down to its next exchange: %s" % ContactWords.next(state, contact, 30060.0)
	)
	check.call(ContactWords.needs(state, contact) == "N1 needs an instruction", "and says who needs an instruction")
	check.call(
		ContactWords.unit(state, contact, first) == "N1 (pressured, shaken) needs an instruction",
		"a unit in contact says how worn it is, and what it needs: %s" % ContactWords.unit(state, contact, first)
	)
	check.call(ContactWords.unit(state, contact, third) == "N3 has no instruction", "another seat's unit is that seat's to instruct")
	check.call(
		ContactWords.enemy(state, contact, "enemy 1", 30060.0) == "Enemy 1: in view now, about 600 m north-east of N1",
		"the enemy in view, from the nearest unit: %s" % ContactWords.enemy(state, contact, "enemy 1", 30060.0)
	)
	check.call(
		ContactWords.enemy(state, contact, "enemy 2", 30060.0) == "Enemy 2: 20 min old, now suspected, about 1.5 km south of N3",
		"the enemy as last reported: %s" % ContactWords.enemy(state, contact, "enemy 2", 30060.0)
	)
	check.call(ContactWords.enemy(state, contact, "enemy 7", 30060.0) == "Enemy 7", "the enemy without a report")
	check.call(ContactWords.last(state, contact, 30060.0) == "" and ContactWords.results(contact).is_empty(), "before its first exchange, a contact has no result")
	contact.last = {
		"number": 2,
		"at": 30300,
		"nato_roll": 2,
		"russia_roll": 5,
		"edge": {"side": "russia", "clear": true},
		"units": [
			{"unit": "N1", "response": "withdraw", "effects": ["fails to withdraw and stays engaged: now depleted", "loses readiness: now shaken"]},
			{"unit": "N3", "response": "hold"},
		],
	}
	contact.erase("next_exchange")
	contact.near = [
		{"unit": "N4", "enemy": "enemy 1", "apart": "out_of_reach"},
		{"unit": "N6", "enemy": "enemy 1", "apart": "unarmed"},
		{"unit": "N5", "enemy": "enemy 2", "apart": "out_of_reach"},
	]
	check.call(ContactWords.last(state, contact, 30400.0) == "Exchange 2, 08:25:00: the enemy had a clear edge", "the last exchange says who had the edge: %s" % ContactWords.last(state, contact, 30400.0))
	check.call(ContactWords.dice(contact) == "The dice: NATO 2, Russia 5.", "and the dice, for those who ask")
	check.call(
		ContactWords.results(contact)
		== PackedStringArray(["N1 tried to withdraw: fails to withdraw and stays engaged, now depleted; loses readiness, now shaken", "N3 held: nothing changed for it"]),
		"and what came of it for each unit: %s" % [ContactWords.results(contact)]
	)
	check.call(
		ContactWords.unit(state, contact, first) == "N1 (pressured, shaken) needs an instruction; last time it tried to withdraw",
		"a unit without an instruction says what it did last time: %s" % ContactWords.unit(state, contact, first)
	)
	check.call(
		ContactWords.next(state, contact, 30400.0) == "Next exchange once units are within reach of each other again",
		"an exchange that waits says what for: %s" % ContactWords.next(state, contact, 30400.0)
	)
	check.call(
		ContactWords.near(contact) == "Near, not in it: N4 and N5 (the enemy is out of their reach), N6 (no weapons)",
		"units near a contact say why they aren't in it: %s" % ContactWords.near(contact)
	)
	first.on_contact = {"response": "hold", "withdraw_at": "depleted"}
	check.call(ContactWords.unit(state, contact, first) == "N1 (pressured, shaken): hold; withdraw when depleted", "an instruction shows on the card: %s" % ContactWords.unit(state, contact, first))
	check.call(state.awaiting(3).is_empty() and ContactWords.needs(state, contact) == "", "and the contact no longer waits")


## Who holds an objective, apart from the contest, and why the side's
## units on it don't take it.
func _check_objective_words() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	check.call(Describe.objective(state, 0) == PackedStringArray(["Held by your side"]), "an objective says who holds it: %s" % [Describe.objective(state, 0)])
	check.call(
		Describe.objective(state, 1) == PackedStringArray(["Held by the enemy", "Contested: units of both sides are on it"]),
		"and apart from that, whether it is contested: %s" % [Describe.objective(state, 1)]
	)
	state.take_update({"type": "update", "units": [Messages.unit("N1", {"status": "on_map", "contact": 3.0})]}, 2000)
	# Who holds it, whether it is contested, what keeps N1 from taking it,
	# and what that says.
	var cases := [
		["russia", false, "holds_no_ground", "N1 is on it, but its kind can't take or hold objectives"],
		["russia", false, "broken", "N1 is on it, but broken: it can't take or hold it"],
		["russia", true, "fighting", "N1 is on it, but can't take it before contact 3 is over"],
		["nato", true, "fighting", "N1 is on it, in contact 3"],
		["russia", true, "", "N1 is on it, but can't take it while the enemy is too"],
		["nato", false, "", "N1 is on it"],
	]
	for case: Array in cases:
		var on_it := {"unit": "N1"}
		if case[2] != "":
			on_it.cannot_take = case[2]
		state.take_update({"type": "update", "holds": [{"objective": 1, "holder": case[0], "contested": case[1], "units": [on_it]}]}, 2100)
		var said := Describe.standing(state, 1)
		check.call(said == PackedStringArray([case[3]]), "a unit on an objective: %s, not %s" % [case[3], said])


func _check_drafts() -> void:
	var standing := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0}})
	var draft := OrderDraft.for_unit(standing)
	check.call(draft.action == "" and draft.response == "", "a new order has nothing in it yet")
	check.call(draft.missing(FRAME).begins_with("Choose what it should do"), "an empty order says what it needs")
	var a := Vector2(1234.5, 6789.1)
	var b := Vector2(2000.0, 3000.0)
	var c := Vector2(2500.0, 3500.0)
	draft.move_to(a)
	check.call(draft.to_order(FRAME) == {"unit": "N1", "action": "move", "to": "FE 0123 0678"}, "a move goes to a grid reference: %s" % [draft.to_order(FRAME)])
	draft.move_to(b, true)
	draft.move_to(c, true)
	var order := draft.to_order(FRAME)
	check.call(order.via == ["FE 0123 0678", "FE 0200 0300"] and order.to == "FE 0250 0350", "places added on the way come before where it goes: %s" % [order])
	draft.move_to(a)
	check.call(not draft.to_order(FRAME).has("via"), "a new place to go starts the move again")
	draft.at_least_minutes = 20
	draft.purpose = " Screen the bridge "
	order = draft.to_order(FRAME)
	check.call(order.at_least_minutes == 20 and order.purpose == "Screen the bridge", "a move can be deliberate, and say what it is for")
	check.call(draft.describe(FRAME)[0] == "Move to FE 0123 0678, taking at least 20 minutes.", "a move reads as words: %s" % draft.describe(FRAME)[0])
	draft.stand("hold")
	check.call(draft.to_order(FRAME) == {"unit": "N1", "action": "hold", "purpose": "Screen the bridge"}, "an order to hold names no places and takes no time")
	draft.leave_by("Polna east")
	draft.move_to(b, true)
	order = draft.to_order(FRAME)
	check.call(
		order.action == "leave" and order.by == "Polna east" and order.via == ["FE 0200 0300"] and not order.has("to"),
		"an order to leave names its way, and places to pass: %s" % [order]
	)
	draft.withdraw_at = "depleted"
	check.call(draft.missing(FRAME).begins_with("Choose its response"), "a limit with no response says what it needs")
	draft.response = "hold"
	draft.set_withdraw_to(c)
	order = draft.to_order(FRAME)
	check.call(
		order.on_contact == {"response": "hold", "withdraw_at": "depleted", "withdraw_to": "FE 0250 0350"},
		"an order carries its instruction for contact: %s" % [order.on_contact]
	)
	check.call(draft.describe(FRAME)[1] == "On contact: hold; withdraw when depleted, to FE 0250 0350.", "an instruction reads as words: %s" % draft.describe(FRAME)[1])
	draft.move_to(Vector2(-200000.0, 0.0))
	check.call(draft.missing(FRAME) == "A place in the order is off the map.", "a place off the grid's squares is not sent")
	# A unit keeps its instruction, as the server gave it, until changed.
	var instructed := Messages.unit(
		"N1",
		{
			"status": "on_map",
			"contact": 4.0,
			"on_contact": {"response": "reserve", "withdraw_to": {"x": 7.0, "y": 8.0, "grid": "FE 5372 9802"}},
		}
	)
	draft = OrderDraft.for_unit(instructed)
	var help := OrderDraft.action_help("reorganize", Messages.RULES)
	check.call(
		help.contains("readiness takes 30 min, and a step of strength 2 h.") and help.contains("sees only half as far as a unit that holds"),
		"an order's help has the rules' numbers: %s" % help
	)
	check.call(OrderDraft.action_help("observe", Messages.RULES).ends_with("It sees 1.5 times as far as a unit that holds."), "and says how much farther a unit sees while it observes")
	check.call(OrderDraft.action_help("observe", {}) == OrderDraft.ACTION_HELP.observe, "it does without them when the server gives none")
	check.call(
		OrderDraft.exchange_help(Messages.RULES) == "An exchange comes every 30 min of a contact, or every 15 min at close quarters.",
		"the help says how often exchanges come: %s" % OrderDraft.exchange_help(Messages.RULES)
	)
	check.call(draft.action == "hold", "a unit in contact is ordered to hold, the usual answer")
	check.call(
		draft.to_order(FRAME).on_contact == {"response": "reserve", "withdraw_to": "FE 5372 9802"},
		"a new order keeps the unit's instruction: %s" % [draft.to_order(FRAME)]
	)
	check.call(draft.describe(FRAME)[1] == "On contact: stay in reserve; withdraw to FE 5372 9802.", "reserve reads as words: %s" % draft.describe(FRAME)[1])


func _check_alerts() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	state.seat = {"name": "1st platoon", "side": "nato", "units": ["N1"]}
	var alerts := Alerts.new()
	var report := {"type": "contact_report", "contact": 3, "next_exchange": "D1 08:25:00", "awaiting": ["N1", "N3"]}
	check.call(alerts.take_entries(state, [Messages.event_entry(3, report)], true), "a contact that waits on the player calls for attention")
	check.call(alerts.items.is_empty(), "and leaves the rest to its card")
	check.call(not alerts.take_entries(state, [Messages.event_entry(4, report)], false), "the backlog a seat brings calls for no attention")
	report.awaiting = ["N3"]
	check.call(not alerts.take_entries(state, [Messages.event_entry(5, report)], true), "nor does a contact that waits on another seat")
	var returned := {"type": "order_returned", "order": "N1-2", "unit": "N1", "reason": "it cannot get there"}
	alerts.take_entries(state, [Messages.event_entry(6, returned)], false)
	check.call(alerts.items.is_empty(), "an order that came back long ago is no alert")
	alerts.take_entries(state, [Messages.event_entry(7, returned)], true)
	check.call(
		alerts.items.size() == 1 and Alerts.title(alerts.items[0]) == "Order N1-2 came back" and Alerts.text(alerts.items[0], state) == "N1: It cannot get there.",
		"an order that came back is an alert: %s" % Alerts.text(alerts.items[0], state)
	)
	var theirs := {"type": "order_returned", "order": "N2-1", "unit": "N2", "reason": "it cannot get there"}
	alerts.take_entries(state, [Messages.event_entry(8, theirs)], true)
	check.call(alerts.items.size() == 1, "another seat's orders raise no alert")
	alerts.order_taken("N1")
	check.call(alerts.items.is_empty(), "a new order for the unit puts away what came back")
	var lost := {
		"type": "objective_changed",
		"objective": "Bridge",
		"kind": "bridge",
		"tier": "secondary",
		"at": "FE 0003 0004",
		"holder": "russia",
		"contested": false,
		"taken_from": "nato",
	}
	alerts.take_entries(state, [Messages.event_entry(9, lost)], true)
	var alert := alerts.find("objective:Bridge")
	check.call(Alerts.title(alert) == "Objective lost" and Alerts.text(alert, state) == "The enemy took Bridge (bridge, secondary).", "a lost objective is an alert")
	check.call(alert.place.get("x") == 30.0, "an objective's alert knows where it is")
	var contested := lost.duplicate()
	contested.contested = true
	contested.taken_from = null
	alerts.take_entries(state, [Messages.event_entry(10, contested)], true)
	alert = alerts.find("objective:Bridge")
	check.call(
		alerts.items.size() == 1 and Alerts.text(alert, state) == "Your units are on Bridge (bridge, secondary), but the enemy still holds it.",
		"an objective's alert says what happened last: %s" % Alerts.text(alert, state)
	)
	state.take_update({"type": "update", "holds": [{"objective": 1, "holder": "russia", "contested": true, "units": [{"unit": "N1", "cannot_take": "holds_no_ground"}]}]}, 2000)
	check.call(
		Alerts.text(alert, state).ends_with("still holds it. N1 is on it, but its kind can't take or hold objectives."),
		"and why the units on it don't take it: %s" % Alerts.text(alert, state)
	)
	var quiet := contested.duplicate()
	quiet.contested = false
	alerts.take_entries(state, [Messages.event_entry(11, quiet)], true)
	check.call(alerts.items.is_empty(), "an objective's alert goes when the contest ends and nothing changed hands")
	alerts.take_entries(state, [Messages.event_entry(12, lost)], true)
	alerts.dismiss("objective:Bridge")
	check.call(alerts.items.is_empty(), "an alert can be put away")


## What each of the log's filters shows, of a contact's course.
func _check_log_filter() -> void:
	check.call(LogFilter.names("N1's order N1-2 is done", "N1"), "a text names a unit in N1's")
	check.call(LogFilter.names("move ends: N1", "N1"), "a text names a unit at its end")
	for other: String in ["N12 holds", "AN1 holds", "nothing"]:
		check.call(not LogFilter.names(other, "N1"), "'%s' does not name N1" % other)
	var entries: Array[Dictionary] = [
		Messages.event_entry(1, {"type": "report"}, "N1 sees enemy 1."),
		Messages.event_entry(2, {"type": "move_ordered", "unit": "N2"}, "N2 sets off."),
		Messages.event_entry(3, {"type": "contact_report", "contact": 1}, "Contact 1: N1 meets enemy 1."),
		Messages.event_entry(4, {"type": "contact_report", "contact": 2}, "Contact 2: N2 meets enemy 2."),
		Messages.event_entry(5, {"type": "exchange_rolled", "contact": 1}, "Contact 1's exchange is even."),
		Messages.event_entry(6, {"type": "exchange_rolled", "contact": 2}, "Contact 2's exchange is even."),
		Messages.event_entry(7, {"type": "contact_left", "contact": 1, "unit": "N1"}, "N1 is out of contact 1."),
		Messages.event_entry(8, {"type": "exchange_rolled", "contact": 1}, "Contact 1's exchange is even."),
		Messages.event_entry(9, {"type": "objective_changed"}, "The enemy took Bridge."),
		Messages.event_entry(10, {"type": "weather"}, "It rains."),
	]
	var wanted := {
		LogFilter.ALL: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
		LogFilter.UNIT: [1, 3, 5, 7],
		LogFilter.CONTACTS: [3, 4, 5, 6, 7, 8],
		LogFilter.OBJECTIVES: [9],
		LogFilter.ORDERS: [2],
		LogFilter.SIGHTINGS: [1],
	}
	check.call(wanted.keys() == LogFilter.NAMES.keys(), "every filter is checked")
	for choice: String in wanted:
		var filter := LogFilter.new(choice, "N1")
		var shown := []
		for entry in entries:
			if filter.takes(entry):
				shown.append(entry.seq)
		check.call(shown == wanted[choice], "the %s filter shows %s, not %s" % [choice, wanted[choice], shown])
