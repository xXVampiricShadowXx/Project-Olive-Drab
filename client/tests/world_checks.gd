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
	check.call(state.hold_of(0) == {"holder": "own", "contested": false}, "the side holds the first objective")
	check.call(state.hold_of(1) == {"holder": "enemy", "contested": true}, "the enemy holds the second, contested")
	check.call(state.hold_of(7) == {"holder": "", "contested": false}, "an objective out of the list has no holder")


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
	check.call("In contact (contact 3)" in lines, "a unit's lines say it is in contact")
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
	check.call(report[2] == "In view now", "a report says when the enemy is in view: %s" % report[2])
	var old := Messages.enemy("enemy 2", 500.0, 600.0, 28850)
	old.merge({"in_view": false, "now": "suspected"}, true)
	report = Describe.enemy(old, 30000.0)
	check.call(report[2] == "19 min old: now suspected", "a report says how old it is, and how far to trust it: %s" % report[2])
	old.now = "none"
	report = Describe.enemy(old, 100000.0)
	check.call(report[1] == "Reported at D1 08:00:50, not moving", "a report from another day says which: %s" % report[1])
	check.call(report[2] == "19 h 45 min old: now too old to go by", "a report can be too old: %s" % report[2])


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
	var in_contact := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0}, "contact": 3.0})
	state.take_update({"type": "update", "clock": {"now": 30060}, "units": [in_contact]}, 2000)
	var alerts := Alerts.new()
	var report := {
		"type": "contact_report",
		"contact": 3,
		"own_units": ["N1 at FE 0010 0020"],
		"observed": ["enemy 1 at FE 005 006 (reported)"],
		"next_exchange": "D1 08:25:00",
		"immediate": false,
		"awaiting": ["N1", "N3"],
	}
	check.call(alerts.take_entries(state, [Messages.event_entry(3, report)], true), "a contact that waits on the player calls for attention")
	check.call(alerts.items.size() == 1, "a contact that waits on the player is an alert")
	var alert := alerts.items[0]
	check.call(Alerts.title(alert) == "Contact 3", "a contact's alert names it")
	var words := Alerts.text(alert, state, 30060.0)
	check.call(words == "N1 needs an instruction by 08:25:00, in 4 min (4 s for you).", "a contact's alert names only the seat's units: %s" % words)
	words = Alerts.text(alert, state, 30180.0)
	check.call(words == "N1 needs an instruction by 08:25:00, in 2 min (2 s for you).", "and counts down to its deadline: %s" % words)
	var chosen := {"type": "response_chosen", "contact": 3, "unit": "N1", "response": "hold", "source": "no instruction by the deadline"}
	alerts.take_entries(state, [Messages.event_entry(4, chosen)], true)
	check.call(
		Alerts.text(alerts.items[0], state, 30060.0) == "N1 has no instruction, and fights on the default response.",
		"after the deadline, the alert says the unit fights on the default: %s" % Alerts.text(alerts.items[0], state, 30060.0)
	)
	var answered := in_contact.duplicate(true)
	answered["on_contact"] = {"response": "withdraw"}
	state.take_update({"type": "update", "clock": {"now": 30070}, "units": [answered]}, 2500)
	alerts.refresh(state)
	check.call(alerts.items.is_empty(), "a contact's alert goes once its units have an instruction")
	check.call(not alerts.take_entries(state, [Messages.event_entry(5, report)], false), "the backlog a seat brings calls for no attention")
	check.call(alerts.items.is_empty(), "a contact whose units have an instruction raises no alert")
	var returned := {"type": "order_returned", "order": "N1-2", "unit": "N1", "reason": "it cannot get there"}
	alerts.take_entries(state, [Messages.event_entry(6, returned)], false)
	check.call(alerts.items.is_empty(), "an order that came back long ago is no alert")
	alerts.take_entries(state, [Messages.event_entry(7, returned)], true)
	check.call(
		alerts.items.size() == 1 and Alerts.title(alerts.items[0]) == "Order N1-2 came back" and Alerts.text(alerts.items[0], state, 30060.0) == "N1: It cannot get there.",
		"an order that came back is an alert: %s" % Alerts.text(alerts.items[0], state, 30060.0)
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
	alert = alerts.find("objective:Bridge")
	check.call(Alerts.title(alert) == "Objective lost" and Alerts.text(alert, state, 30060.0) == "The enemy took Bridge (bridge, secondary).", "a lost objective is an alert")
	check.call(alert.place.get("x") == 30.0, "an objective's alert knows where it is")
	var contested := lost.duplicate()
	contested.contested = true
	contested.taken_from = null
	alerts.take_entries(state, [Messages.event_entry(10, contested)], true)
	alert = alerts.find("objective:Bridge")
	check.call(
		alerts.items.size() == 1 and Alerts.text(alert, state, 30060.0) == "Your units stand on Bridge (bridge, secondary), which the enemy still holds.",
		"an objective's alert says what happened last: %s" % Alerts.text(alert, state, 30060.0)
	)
	var quiet := contested.duplicate()
	quiet.contested = false
	alerts.take_entries(state, [Messages.event_entry(11, quiet)], true)
	check.call(alerts.items.is_empty(), "an objective's alert goes when the contest ends and nothing changed hands")
	alerts.take_entries(state, [Messages.event_entry(12, lost)], true)
	alerts.dismiss("objective:Bridge")
	check.call(alerts.items.is_empty(), "an alert can be put away")
	var three: Array[String] = ["N1", "N2", "N3"]
	check.call(Alerts.listed(three) == "N1, N2 and N3", "ids are listed as people write them")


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
