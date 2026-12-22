# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of what the client makes of the server's messages, with
## messages made up in the protocol's form, so they need no server; of the
## orders it writes, the alerts it raises and the log's filters; and of
## the seats the client keeps, and the words it shows.
extends RefCounted

const Messages := preload("res://tests/messages.gd")
const Tools := preload("res://tests/tools.gd")
const FRAME := Messages.FRAME

var check: Callable


func _init(check_with: Callable) -> void:
	check = check_with


func run() -> void:
	_check_snapshot()
	_check_update()
	_check_clock()
	_check_the_end()
	_check_routes()
	_check_times()
	_check_seat()
	_check_addresses()
	_check_seat_store()
	_check_solo_worlds()
	_check_words()
	_check_card_words()
	_check_interrupted_words()
	_check_contacts()
	_check_objective_words()
	_check_drafts()
	_check_new_instructions()
	_check_preview_words()
	_check_alerts()
	_check_stopped_alerts()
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
	# On Windows the socket can stay in CONNECTING for the full 30 s
	# before reporting the failure, even on loopback.
	var give_up := Time.get_ticks_msec() + (35000 if OS.get_name() == "Windows" else 10000)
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
	check.call(panel.take_answer(9, true, "N1-9") == null, "an answer to no order sent from here is let be")
	var answered := panel.take_answer(7, true, "N1-1")
	check.call(answered != null and answered.unit == "N1" and answered.action == "move", "the answer is for the unit's order")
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
	await _check_panel_preview(tree, panel, state)
	await _check_panel_in_contact(tree, panel, state)
	panel.queue_free()
	await tree.process_frame


## What the panel asks the server of the order being written, and what it
## makes of the answer.
func _check_panel_preview(tree: SceneTree, panel: OrdersPanel, state: WorldState) -> void:
	var asked: Array[Dictionary] = []
	panel.preview_requested.connect(func(order: Dictionary) -> void: asked.append(order))
	panel.place(Vector2(1234.5, 6789.1))
	await tree.create_timer(0.5).timeout
	check.call(asked.is_empty() and panel.preview_text() == "", "a server that gives no previews is not asked for one: %s" % [asked])
	state.takes = Messages.TAKES
	panel.cancel()
	panel.show_unit(state, FRAME, "N1")
	await tree.create_timer(0.5).timeout
	check.call(asked.is_empty() and panel.preview_text() == "", "nor is there anything to ask of an order not written yet: %s" % [asked])
	panel.place(Vector2(1234.5, 6789.1))
	panel.draft.response = "hold"
	panel.draft.purpose = "Screen the bridge"
	panel.draft.after_contact = "wait"
	panel.refresh()
	check.call(panel.preview_text() == "Working out what it would do…", "the panel says that it is asking: %s" % panel.preview_text())
	check.call(asked.is_empty(), "it doesn't ask at every step of the order")
	await tree.create_timer(0.5).timeout
	check.call(
		asked == ([{"unit": "N1", "action": "move", "to": "FE 0123 0678"}] as Array[Dictionary]),
		"it asks where the unit would go, without what makes no difference to that: %s" % [asked]
	)
	panel.asked(21)
	panel.take_preview(20, Messages.preview(), "")
	check.call(panel.preview.is_empty(), "an answer to an older question is let be")
	panel.take_preview(21, Messages.preview(), "")
	check.call(
		panel.preview.has("route") and panel.preview_text().begins_with("2.4 km: there at ") and panel.preview_text().contains(", in 38 min (38 s for you)"),
		"it says what the order would do, from now: %s" % panel.preview_text()
	)
	panel.draft.response = "attack"
	panel.draft.purpose = ""
	panel.refresh()
	check.call(panel.preview.has("route"), "what makes no difference to the way leaves the answer be")
	# Where it withdraws to counts too, whatever its response is.
	panel.draft.set_withdraw_to(Vector2(10.0, 20.0))
	panel.refresh()
	check.call(panel.preview.is_empty(), "a change to where it goes lets go of the last answer")
	await tree.create_timer(0.5).timeout
	check.call(
		asked.size() == 2 and asked[1].on_contact == {"response": "withdraw", "withdraw_to": "FE 0001 0002"},
		"it asks again, with where the unit would withdraw to: %s" % [asked]
	)
	panel.asked(22)
	panel.take_preview(22, {}, "too many questions at once")
	check.call(panel.preview_text() == "No preview: too many questions at once.", "it says why there is no answer: %s" % panel.preview_text())
	# News of the enemy may change the answer, and so does time.
	panel.take_changes({"units": [], "enemies": ["enemy 1"], "holds": [], "contacts": false})
	await tree.create_timer(1.3).timeout
	check.call(asked.size() == 3, "it asks again once the side learns more: %d" % asked.size())
	panel.take_changes({"units": ["N2"], "enemies": [], "holds": [], "contacts": false})
	await tree.create_timer(1.3).timeout
	check.call(asked.size() == 3, "but not for what makes no difference: %d" % asked.size())
	panel.cancel()
	check.call(panel.preview_text() == "" and not panel.preview.has("route"), "an order started again has no preview")


## A unit in contact, whose move waits: the panel starts with new
## instructions for it, and lets the player choose what becomes of the
## move.
func _check_panel_in_contact(tree: SceneTree, panel: OrdersPanel, state: WorldState) -> void:
	var fighting := {
		"status": "on_map",
		"at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"},
		"contact": 3.0,
		"waiting": {"order": "N1-1", "action": "move", "to": {"grid": "FE 0100 0200"}, "paused": true, "owes_s": 900},
	}
	state.take_update({"type": "update", "units": [Messages.unit("N1", fighting)], "contacts": [Messages.contact(3)]}, 2000)
	panel.show_unit(state, FRAME, "")
	panel.show_unit(state, FRAME, "N1")
	await tree.process_frame
	check.call(panel.draft.action == "instruct", "a unit in contact gets new instructions, unless the player says otherwise: %s" % panel.draft.action)
	check.call(_shown_text(panel).contains("Its order to move to FE 0100 0200 still waits."), "the panel says that they leave its move be: %s" % _shown_text(panel))
	var choices := _shown_options(panel)
	check.call(choices.has(OrdersPanel.AFTER_CONTACT_NAMES[""]), "and offers what becomes of the move after the contact: %s" % [choices])
	panel.draft.stand("hold")
	panel.refresh()
	check.call(_shown_text(panel).contains("This replaces its order to move to FE 0100 0200, which waits."), "an order to hold ends the move, and the panel says so")
	check.call(not _shown_options(panel).has(OrdersPanel.AFTER_CONTACT_NAMES[""]), "a unit that holds has no move to go on with: %s" % [_shown_options(panel)])
	# A server from before the client leaves out what it doesn't know.
	state.takes = []
	panel.show_unit(state, FRAME, "")
	panel.show_unit(state, FRAME, "N1")
	await tree.process_frame
	check.call(panel.draft.action == "hold", "an older server's unit in contact is ordered to hold: %s" % panel.draft.action)
	check.call(
		not _shown_buttons(panel).has("Carry on") and not _shown_options(panel).has(OrdersPanel.AFTER_CONTACT_NAMES[""]),
		"and what the server doesn't take is not offered: %s" % [_shown_buttons(panel)]
	)


## What a panel's labels say, of those that show.
static func _shown_text(panel: Control) -> String:
	var said := PackedStringArray()
	for label: Label in panel.find_children("*", "Label", true, false):
		if label.is_visible_in_tree():
			said.append(label.text.replace("\u00a0", " "))
	return "\n".join(said)


## What a panel's buttons say, of those that show.
static func _shown_buttons(panel: Control) -> Array[String]:
	var said: Array[String] = []
	for button: Button in panel.find_children("*", "Button", true, false):
		if button.is_visible_in_tree():
			said.append(button.text)
	return said


## What is chosen in a panel's lists, of those that show.
static func _shown_options(panel: Control) -> Array[String]:
	var said: Array[String] = []
	for option: OptionButton in panel.find_children("*", "OptionButton", true, false):
		if option.is_visible_in_tree():
			said.append(option.text)
	return said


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
	check.call(not state.ended() and state.summary.is_empty(), "the world has not ended, so there is no summary")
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
	check.call(not changed.ended and state.summary.is_empty(), "and the world goes on")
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
	# A server that says whether the world has begun is taken at its word.
	waiting.view.clock.merge({"begun": false, "begins_in_s": 90})
	state = WorldState.new()
	state.take_snapshot(waiting, 1000)
	check.call(not state.begun() and state.now(61000) == 28800.0, "a world that has not begun stands at its start")
	check.call(state.begins_in(61000) == 30.0, "it is known how long is left until it begins: %f" % state.begins_in(61000))
	check.call(state.begins_in(200000) == 0.0, "and never less than nothing")
	state.take_update({"type": "update", "clock": {"now": 28800, "begun": false}}, 62000)
	check.call(not state.begun() and state.begins_in(63000) == -1.0, "one that waits for its host begins no one knows when")
	state.take_update({"type": "update", "clock": {"now": 28800, "begun": true}}, 91000)
	check.call(state.begun() and state.now(92000) == 28860.0, "it runs from the moment the server says so: %f" % state.now(92000))


## A world that ends, with an update that says how it went: nothing in it
## waits for the player any more, and nothing is still to come.
func _check_the_end() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	var fighting := Messages.unit(
		"N1",
		{
			"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}, "contact": 3.0, "after_contact": "wait",
			"waiting": {"order": "N1-2", "action": "move", "to": {"grid": "FE 0100 0200"}, "paused": true, "owes_s": 900},
		}
	)
	state.take_update({"type": "update", "clock": {"now": 30060}, "units": [fighting], "contacts": [Messages.contact(3)]}, 2000)
	check.call(state.awaiting(3) == (["N1"] as Array[String]), "while the world runs, a contact waits on the player")
	var before := "\n".join(Describe.unit(state, FRAME, state.unit("N1"), 30060.0))
	check.call(before.contains("Waits to go on") and before.contains("it waits for orders afterwards"), "and a unit says what it is to do: %s" % before)
	var contact := Messages.contact(3)
	contact.erase("next_exchange")
	var over := {"type": "update", "clock": {"now": 79200, "ended": true}, "contacts": [contact], "summary": Messages.summary()}
	var changed := state.take_update(over, 3000)
	check.call(changed.ended and state.ended(), "an update can end the world")
	check.call(state.summary == Messages.summary(), "and say how it went: %s" % state.summary)
	check.call(state.awaiting(3).is_empty(), "no contact waits on the player then")
	var t := state.now(9000)
	check.call(ContactWords.next(state, contact, t) == "It was still going on when the world ended", "one still open has no next exchange: %s" % ContactWords.next(state, contact, t))
	check.call(ContactWords.unit(state, contact, fighting) == "N1 has no instruction", "nor does its unit need one: %s" % ContactWords.unit(state, contact, fighting))
	check.call(
		Describe.unit(state, FRAME, state.unit("N1"), t) == PackedStringArray(["N1, N1 platoon", "Infantry: fresh, steady, unprepared", "Holding at FE 0010 0020", "In contact 3"]),
		"a unit says how it stands, and no longer what it is to do: %s" % [Describe.unit(state, FRAME, state.unit("N1"), t)]
	)
	var moving := {"points": [[79000.0, 100.0, 200.0], [79500.0, 100.0, 700.0]], "to": {"grid": "FE 0010 0070"}, "arrives": 79500}
	check.call(
		Describe.going(state, {"route": moving}, t) == "Was on its way to FE 0010 0070 when the world ended",
		"one that was moving never gets there: %s" % Describe.going(state, {"route": moving}, t)
	)
	var late := Describe.unit(state, FRAME, state.unit("N2"), t)
	check.call(late[late.size() - 1] == "Never came: it was due at 09:30", "one that was still to come never did: %s" % [late])
	changed = state.take_update({"type": "update", "clock": {"now": 79200, "ended": true}}, 4000)
	check.call(not changed.ended and not state.summary.is_empty(), "a world ends once, and its summary stays")
	# The seat taken again, or for the first time, once it is over.
	var again := Messages.snapshot()
	again.view.clock = {"now": 79200, "ended": true}
	again.view.summary = Messages.summary()
	state = WorldState.new()
	state.take_snapshot(again, 1000)
	check.call(state.ended() and state.summary == Messages.summary(), "a snapshot of a world that has ended has its summary")
	again.view.erase("summary")
	state.take_snapshot(again, 2000)
	check.call(state.ended() and state.summary.is_empty(), "but not from an older server")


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
	var path := Tools.folder("seats").path_join("seats.cfg")
	var store := SeatStore.new(path)
	check.call(store.seats().is_empty(), "no seats are kept at first")
	var seat := {"name": "A Company", "side": "nato", "units": []}
	store.remember("ws://127.0.0.1:7820", "token-1", seat, "A test", "Alex")
	check.call(store.token_for("ws://127.0.0.1:7820", "A Company") == "token-1", "a seat's token is kept")
	# Taken again with the token, the server gives no new one.
	store.remember("ws://127.0.0.1:7820", "", seat, "A test", "Alex")
	var kept := SeatStore.new(path).seats()
	check.call(kept.size() == 1 and kept[0].token == "token-1", "the token stays when the seat is taken again")
	check.call(kept[0].world == "A test" and kept[0].side == "nato", "a seat keeps its world and side")
	store.forget(str(kept[0].key))
	check.call(SeatStore.new(path).seats().is_empty(), "a seat can be forgotten")
	Tools.clear(path.get_base_dir())


## The worlds to play alone, and how each stands.
func _check_solo_worlds() -> void:
	var path := Tools.folder("worlds").path_join("solo")
	var solo := SoloWorlds.new(path)
	check.call(solo.worlds().is_empty(), "at first there is no world to go on with")
	var first := solo.new_folder()
	DirAccess.make_dir_recursive_absolute(first)
	check.call(solo.worlds().is_empty(), "a folder that no world was served from is not one")
	solo.remember(first, {"type": "serving", "world": "A test", "side": "nato", "address": "ws://127.0.0.1:7", "invite": "QF7M-2KXD-9TWB"})
	var second := solo.new_folder()
	DirAccess.make_dir_recursive_absolute(second)
	solo.remember(second, {"type": "serving", "world": "A test", "side": "russia", "began": 1000000, "ends": 1050400})
	var kept := SoloWorlds.new(path).worlds()
	check.call(kept.map(func(world: Dictionary) -> String: return world.folder) == [second, first], "each world has its folder, and the one played last comes first: %s" % [kept])
	check.call(kept[1].world == "A test" and kept[1].side == "nato", "the client keeps what the program said of a world")
	check.call(not kept[1].has("invite") and not kept[1].has("address"), "but not where it was served that time")
	var standing := [SoloWorlds.standing(kept[1], 0.0), SoloWorlds.standing(kept[0], 1000400.0), SoloWorlds.standing(kept[0], 1050400.0)]
	check.call(standing == ["Its clock waits for you to start it", "It runs on, and ends in 13 h 53 min", "It is over"], "a world's words follow its clock: %s" % [standing])
	check.call(not SoloWorlds.is_over(kept[1], 9e9) and SoloWorlds.is_over(kept[0], 1050400.0), "a world that never began is never over")
	solo.remember(second, {"over": true})
	check.call(SoloWorlds.standing(solo.worlds()[0], 1000400.0) == "It is over", "one that ended before its time is: %s" % [solo.worlds()[0]])
	solo.remember(first, {"type": "begun", "began": 2000000, "ends": 2050400})
	kept = solo.worlds()
	check.call(kept[0].folder == first and kept[0].side == "nato" and kept[0].ends == 2050400, "a world's note says when its clock started: %s" % kept[0])
	Tools.clear(path.get_base_dir())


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
	check.call(
		lines[3] == "Going to FE 0010 0020: there at 08:30:00, in 10 min (10 s for you)",
		"a moving unit's lines say where it goes, and when it gets there, to the second: %s" % lines[3]
	)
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
	worn.recovery = {"steps": [{"at": 33600, "readiness": "recovering", "strength": "pressured"}], "ends_first": true}
	check.call(
		Describe.recovery(state, worn, 30000.0).ends_with("recovering at 09:20, in 1 h 00 min (1 min for you). The world ends before it recovers more"),
		"and what won't come back in time: %s" % Describe.recovery(state, worn, 30000.0)
	)
	worn.recovery = {"steps": [], "ends_first": true}
	check.call(Describe.recovery(state, worn, 30000.0) == "It doesn't recover before the world ends", "or that nothing does")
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


## What becomes of an order that a contact held up: what would, what
## did, and why.
func _check_interrupted_words() -> void:
	var move := {"order": "N1-2", "action": "move", "to": {"grid": "FE 0100 0200"}}
	check.call(Describe.task(move) == "move to FE 0100 0200", "an order reads as what it has its unit do")
	check.call(Describe.task({"action": "leave", "by": "Polna east"}) == "leave the map by Polna east", "an order to leave says by which way")
	check.call(Describe.task({"action": "observe"}) == "observe", "an order to stand says how")
	var own := Messages.unit("N1", {"status": "on_map", "at": {"x": 100.0, "y": 200.0}, "contact": 3.0})
	check.call(Describe.outlook(own) == "", "a unit with nothing waiting says nothing of what becomes of it")
	own.waiting = move.merged({"paused": true, "owes_s": 900, "outlook": {"goes_on": false, "cause": "enemy_near", "why": "the rest of its route passes within 500 m of enemy 1, which its side knows of"}})
	check.call(
		Describe.outlook(own) == "If the contact ended now, it would stay and wait for orders, because the rest of its route passes within 500 m of enemy 1, which its side knows of",
		"a unit whose move waits says what would become of it: %s" % Describe.outlook(own)
	)
	own.waiting.outlook = {"goes_on": true, "cause": "told_to_go_on", "why": "its order says to go on"}
	check.call(Describe.outlook(own) == "If the contact ended now, it would go on, because its order says to go on", "or that it would go on: %s" % Describe.outlook(own))
	own.erase("contact")
	check.call(Describe.outlook(own) == "It goes on because its order says to go on", "and out of its contact, that it does: %s" % Describe.outlook(own))
	own.erase("waiting")
	check.call(Describe.interrupted(own, 30000.0) == "" and not Describe.waits_for_orders(own), "a unit whose order no contact held up says nothing of one")
	own.interrupted = move.merged({"at": 29100, "goes_on": false, "cause": "gave_ground", "why": "it gave ground"})
	check.call(
		Describe.interrupted(own, 30000.0) == "Its order to move to FE 0100 0200 ended at 08:05, because it gave ground",
		"a unit says what ended its order: %s" % Describe.interrupted(own, 30000.0)
	)
	check.call(Describe.waits_for_orders(own), "and it waits for its next one")
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	check.call("Waits for orders: a contact ended its last one" in Describe.unit(state, FRAME, own, 30000.0), "which the map's tip says too")
	own.interrupted.merge({"goes_on": true, "cause": "attacking", "why": "it was attacking"}, true)
	check.call(
		Describe.interrupted(own, 30000.0) == "Its order to move to FE 0100 0200 went on at 08:05, after its contact, because it was attacking",
		"or that the order went on: %s" % Describe.interrupted(own, 30000.0)
	)
	check.call(not Describe.waits_for_orders(own), "a unit whose order went on waits for nothing")
	# What it was told to do after a contact counts while it has somewhere
	# to go, other than back from an enemy.
	own.after_contact = "wait"
	check.call(Describe.after_contact(own) == "", "a unit that goes nowhere says nothing of what it does after a contact")
	own.route = {"points": [[29000.0, 0.0, 0.0], [30600.0, 100.0, 200.0]], "to": {"grid": "FE 0010 0020"}, "arrives": 30600}
	check.call(
		"If a contact stops its move, it waits for orders afterwards" in Describe.unit(state, FRAME, own, 30000.0),
		"the tip of one on its way does: %s" % [Describe.unit(state, FRAME, own, 30000.0)]
	)
	own.posture = "withdrawing"
	check.call(Describe.falls_back(own) and Describe.after_contact(own) == "", "but not of one that falls back")
	own.waiting = move
	own.after_contact = "go_on"
	check.call(Describe.after_contact(own) == "If a contact stops its move, it goes on afterwards", "unless a move of its waits: %s" % Describe.after_contact(own))
	own.waiting = {"order": "N1-4", "action": "observe"}
	check.call(not Describe.goes_somewhere(own), "an order to observe goes nowhere")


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
	contact.last.units[0].no_way_out = "every way out leads nearer enemy 1, or passes within 500 m of it"
	check.call(
		ContactWords.results(contact)[0]
		== "N1 tried to withdraw: fails to withdraw and stays engaged, now depleted; loses readiness, now shaken. Every way out leads nearer enemy 1, or passes within 500 m of it",
		"and why a unit found nowhere to go: %s" % ContactWords.results(contact)[0]
	)
	contact.last.units[0].plain = "tried to withdraw, but found no safe way out: now depleted and now shaken"
	check.call(
		ContactWords.results(contact)[0]
		== "N1 tried to withdraw, but found no safe way out: now depleted and now shaken. Every way out leads nearer enemy 1, or passes within 500 m of it",
		"in the server's plain words, where it has them: %s" % ContactWords.results(contact)[0]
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
	var draft := OrderDraft.for_unit(standing, [])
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
	draft = OrderDraft.for_unit(instructed, [])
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
	var limits := {
		["", ""]: "or shaken and outnumbered.",
		["hold", ""]: "Once broken, it withdraws.",
		["hold", "depleted"]: "Once depleted, two steps below fresh, it withdraws.",
		["attack", ""]: "Once depleted, it holds instead, and once broken, it withdraws.",
		["attack", "pressured"]: "It doesn't advance while it fights. Once pressured, one step below fresh, it withdraws.",
		["withdraw", ""]: "with a clear edge can stop it.",
	}
	for chosen: Array in limits:
		var said := OrderDraft.response_help(chosen[0], chosen[1])
		check.call(said.ends_with(limits[chosen]), "the help for %s says when it withdraws: %s" % [chosen, said])
	check.call(OrderDraft.RESPONSES.all(func(response: String) -> bool: return OrderDraft.RESPONSE_HELP.has(response)), "every response has its help")
	check.call(draft.action == "hold", "a unit in contact is ordered to hold, where the server takes no instructions alone")
	check.call(
		draft.to_order(FRAME).on_contact == {"response": "reserve", "withdraw_to": "FE 5372 9802"},
		"a new order keeps the unit's instruction: %s" % [draft.to_order(FRAME)]
	)
	check.call(draft.describe(FRAME)[1] == "On contact: stay in reserve; withdraw to FE 5372 9802.", "reserve reads as words: %s" % draft.describe(FRAME)[1])


## New instructions alone, and what becomes of a move after a contact.
func _check_new_instructions() -> void:
	var own := Messages.unit("N1", {"status": "on_map", "contact": 4.0, "after_contact": "go_on", "on_contact": {"response": "hold"}})
	var draft := OrderDraft.for_unit(own, Messages.TAKES)
	check.call(draft.action == "instruct" and draft.missing(FRAME) == "", "a unit in contact gets new instructions, the usual answer")
	check.call(
		draft.to_order(FRAME) == {"unit": "N1", "action": "instruct", "on_contact": {"response": "hold"}, "after_contact": "go_on"},
		"they keep what it was told to do after a contact: %s" % [draft.to_order(FRAME)]
	)
	check.call(
		draft.describe(FRAME) == PackedStringArray(["Go on with what it is doing.", "On contact: hold.", "If a contact stops its move, it goes on afterwards."]),
		"they read as words: %s" % [draft.describe(FRAME)]
	)
	draft.move_to(Vector2(1234.5, 6789.1))
	check.call(draft.to_order(FRAME).get("after_contact") == "go_on", "a move says what becomes of it after a contact")
	draft.after_contact = ""
	check.call(not draft.to_order(FRAME).has("after_contact"), "a move that leaves it to the unit says nothing of it")
	draft.after_contact = "wait"
	draft.stand("hold")
	check.call(not draft.to_order(FRAME).has("after_contact") and not draft.can_go_on(), "nor does an order that goes nowhere")
	check.call(OrderDraft.AFTER_CONTACT == OrderDraft.AFTER_CONTACT_HELP.keys() and OrderDraft.AFTER_CONTACT == OrdersPanel.AFTER_CONTACT_NAMES.keys(), "every choice has its name and its help")
	check.call(
		OrderDraft.after_contact_help("", Messages.RULES).contains("no enemy your side knows of is within 500 m of the rest of its way"),
		"which has the rules' numbers: %s" % OrderDraft.after_contact_help("", Messages.RULES)
	)


## What an order would do, in words, from the server's preview.
func _check_preview_words() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	var draft := OrderDraft.for_unit(state.unit("N1"), Messages.TAKES)
	draft.move_to(Vector2(30.0, 40.0))
	check.call(
		_previewed(state, draft, Messages.preview())
		== [
			"2.4 km: there at 08:58, in 38 min (38 s for you), if sent now.",
			"2.1 km on road 653; crosses the Marycha by the bridge on road 653.",
			"It passes near enemy 1 (about 300 m), as your side last reported.",
			"There it takes Bridge, unless an enemy is on it.",
			"If it has to fall back from there, it goes to FE 0001 0054: away from enemy 1, to cover in woodland.",
		],
		"a preview says when it gets there, by what way, and what then: %s" % [_previewed(state, draft, Messages.preview())]
	)
	# What changes, and the line that says so.
	var cases := [
		[{"starts": "after_contact"}, 0, "2.4 km: there 38 min after it sets off, once its contact is over."],
		[{"starts": "once_back", "starts_at": 31200}, 0, "2.4 km: there at 09:18. It sets off at 08:40, once it has fallen back."],
		[{"short_by_m": 210.0}, 3, "It can get no nearer: it ends 210 m short."],
		[{"cannot_take": "holds_no_ground"}, 3, "There it stands on Bridge, but can't take it: its kind can't take or hold objectives."],
		[{"cannot_take": "broken"}, 3, "There it stands on Bridge, but can't take it: it is broken."],
		[{"objectives": [0]}, 3, "There it stands on Town hall, which your side holds."],
		[{"objectives": [0, 1]}, 3, "There it takes Town hall and Bridge, unless an enemy is on them."],
		[{"objectives": [7]}, 3, "If it has to fall back from there, it goes to FE 0001 0054: away from enemy 1, to cover in woodland."],
	]
	for case: Array in cases:
		var said := _previewed(state, draft, Messages.preview(case[0]))
		check.call(said[case[1]] == case[2], "a preview with %s says %s, not %s" % [case[0], case[2], said])
	var nowhere := {"from": {"x": 30.0, "y": 40.0}, "why": "every way out leads nearer enemy 1, or passes within 500 m of it"}
	check.call(
		_previewed(state, draft, Messages.preview({"fall_back": nowhere}))[4]
		== "If it has to fall back from there, it finds no safe way: every way out leads nearer enemy 1, or passes within 500 m of it.",
		"or why it would find nowhere to fall back to"
	)
	# An order to stand, one that would come back, and a move to where the
	# unit is.
	var here := {"starts": "now", "from": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}}
	draft.stand("hold")
	draft.response = "withdraw"
	var back := {"from": here.from, "to": {"x": 0.0, "y": 0.0, "grid": "FE 0000 0000"}, "points": [], "why": "back the way it came"}
	check.call(
		_previewed(state, draft, here.merged({"objectives": [1], "fall_back": back}))
		== ["Here it takes Bridge, unless an enemy is on it.", "On contact, it goes to FE 0000 0000: back the way it came."],
		"an order to stand says what the unit is on, and where it would go: %s" % [_previewed(state, draft, here.merged({"objectives": [1], "fall_back": back}))]
	)
	check.call(_previewed(state, draft, here.merged({"there": true})) == ["It is there already."], "a move to where the unit is says so")
	check.call(
		_previewed(state, draft, here.merged({"comes_back": "it can't get to FE 0003 0004"})) == ["This order would come back: it can't get to FE 0003 0004."],
		"an order that would come back says why"
	)
	# What it gets back where it stands, or why nothing.
	state.unit("N1").merge({"readiness": "shaken", "strength": "pressured"}, true)
	draft.stand("hold")
	var rests := {
		"steps": [{"at": 31800, "readiness": "recovering", "strength": "pressured"}, {"at": 33600, "readiness": "steady", "strength": "pressured"}],
		"held_up": "holding",
	}
	check.call(
		_previewed(state, draft, here.merged({"recovery": rests}))
		== ["Recovers undisturbed: recovering at 08:50, in 30 min (30 s for you); steady at 09:20. Its strength comes back only while it reorganizes."],
		"an order to stand says what the unit recovers, and when: %s" % [_previewed(state, draft, here.merged({"recovery": rests}))]
	)
	draft.stand("observe")
	check.call(
		_previewed(state, draft, here.merged({"recovery": {"steps": [], "held_up": "observing"}})) == ["It doesn't recover while it observes."],
		"or why it recovers nothing"
	)
	# In short, for the map.
	draft.move_to(Vector2(30.0, 40.0))
	var arrivals := [
		[{}, "there at 08:58"],
		[{"starts": "after_contact"}, "there 38 min after its contact"],
		[{"starts": "once_back", "starts_at": 31200}, "there at 09:18"],
	]
	for case: Array in arrivals:
		var arrival := PreviewWords.arrival(draft, Messages.preview(case[0]), 30000.0)
		check.call(arrival == case[1], "a preview with %s says %s on the map, not %s" % [case[0], case[1], arrival])
	check.call(PreviewWords.arrival(draft, here, 30000.0) == "" and PreviewWords.arrival(draft, {}, 30000.0) == "", "an order that goes nowhere has no arrival")
	draft.leave_by("Polna east")
	check.call(_previewed(state, draft, Messages.preview({"objectives": []}))[0].begins_with("2.4 km: off the map at 08:58"), "an order to leave says when the unit is gone")
	# The ground may be all there is to say of a way, or nothing.
	var bare := Messages.preview({"objectives": [], "fall_back": {}})
	bare.route.merge({"ground": "", "crossings": [], "passes": []}, true)
	check.call(_previewed(state, draft, bare).size() == 1, "a way with nothing to say of it takes no line: %s" % [_previewed(state, draft, bare)])


## What a preview says of a draft at 08:20, a line each.
static func _previewed(state: WorldState, draft: OrderDraft, preview: Dictionary) -> Array:
	return PreviewWords.lines(state, draft, preview, 30000.0).map(func(line: Array) -> String: return line[0])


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
		alerts.items.size() == 1 and Alerts.title(alerts.items[0]) == "Order N1-2 came back" and _said(alerts.items[0], state) == "N1: It cannot get there.",
		"an order that came back is an alert: %s" % _said(alerts.items[0], state)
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
	check.call(Alerts.title(alert) == "Objective lost" and _said(alert, state) == "The enemy took Bridge (bridge, secondary).", "a lost objective is an alert")
	check.call(alert.place.get("x") == 30.0, "an objective's alert knows where it is")
	var contested := lost.duplicate()
	contested.contested = true
	contested.taken_from = null
	alerts.take_entries(state, [Messages.event_entry(10, contested)], true)
	alert = alerts.find("objective:Bridge")
	check.call(
		alerts.items.size() == 1 and _said(alert, state) == "Your units are on Bridge (bridge, secondary), but the enemy still holds it.",
		"an objective's alert says what happened last: %s" % _said(alert, state)
	)
	state.take_update({"type": "update", "holds": [{"objective": 1, "holder": "russia", "contested": true, "units": [{"unit": "N1", "cannot_take": "holds_no_ground"}]}]}, 2000)
	check.call(
		_said(alert, state).ends_with("still holds it. N1 is on it, but its kind can't take or hold objectives."),
		"and why the units on it don't take it: %s" % _said(alert, state)
	)
	var quiet := contested.duplicate()
	quiet.contested = false
	alerts.take_entries(state, [Messages.event_entry(11, quiet)], true)
	check.call(alerts.items.is_empty(), "an objective's alert goes when the contest ends and nothing changed hands")
	alerts.take_entries(state, [Messages.event_entry(12, lost)], true)
	alerts.dismiss("objective:Bridge")
	check.call(alerts.items.is_empty(), "an alert can be put away")


## What an alert says at 08:20.
static func _said(alert: Dictionary, state: WorldState) -> String:
	return Alerts.text(alert, state, 30000.0)


## A unit whose order a contact ended waits for its next one, and says so
## until it has it.
func _check_stopped_alerts() -> void:
	var state := WorldState.new()
	state.take_snapshot(Messages.snapshot(), 1000)
	state.seat = {"name": "1st platoon", "side": "nato", "units": ["N1"]}
	var alerts := Alerts.new()
	check.call(not alerts.take_units(state, state.unit_ids()) and alerts.items.is_empty(), "units with nothing wrong raise no alert")
	var ended := {"order": "N1-2", "action": "move", "to": {"grid": "FE 0100 0200"}, "at": 29100, "goes_on": false, "cause": "told_to_wait", "why": "its order says to wait"}
	_change(state, "N1", {"interrupted": ended})
	check.call(alerts.take_units(state, ["N1"]), "a unit that waits for orders calls for attention")
	check.call(
		alerts.items.size() == 1 and Alerts.title(alerts.items[0]) == "N1 waits for orders"
		and _said(alerts.items[0], state) == "Its order to move to FE 0100 0200 ended at 08:05, because its order says to wait.",
		"and an alert says why it waits: %s" % _said(alerts.items[0], state)
	)
	check.call(not alerts.take_units(state, ["N1"]) and alerts.items.size() == 1, "once is enough")
	alerts.order_taken("N1")
	check.call(alerts.items.size() == 1, "an order taken doesn't end the wait before the unit has it")
	alerts.dismiss("stopped:N1-2")
	check.call(not alerts.take_units(state, ["N1"]) and alerts.items.is_empty(), "an alert put away stays away as the unit changes")
	_change(state, "N1", {"interrupted": ended.merged({"order": "N1-3"}, true)})
	check.call(alerts.take_units(state, ["N1"]) and alerts.items.size() == 1, "until another order of its ends")
	_change(state, "N1", {})
	check.call(not alerts.take_units(state, ["N1"]) and alerts.items.is_empty(), "with an order to carry out, it waits no more")
	_change(state, "N1", {"interrupted": ended.merged({"goes_on": true, "why": "it was attacking"}, true)})
	check.call(not alerts.take_units(state, ["N1"]), "a unit whose move went on waits for nothing")
	_change(state, "N3", {"interrupted": ended})
	check.call(not alerts.take_units(state, ["N3"]) and alerts.items.is_empty(), "nor is another seat's unit the player's to order")


## Changes a unit of the side's, as an update would.
static func _change(state: WorldState, id: String, fields: Dictionary) -> void:
	var on_map := {"status": "on_map", "at": {"x": 100.0, "y": 200.0, "grid": "FE 0010 0020"}}
	state.take_update({"type": "update", "units": [Messages.unit(id, on_map.merged(fields))]}, 2000)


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
		Messages.event_entry(11, {"type": "instructed", "unit": "N1"}, "N1 has new instructions."),
		# The log starts in the middle of contact 3, so only the plain words
		# tell who is in it.
		Messages.plain_entry(12, {"type": "exchange_rolled", "contact": 3}, "Contact 3's exchange is even.", "Contact 3, exchange 2: neither side had the edge. N1 held."),
		Messages.plain_entry(13, {"type": "exchange_rolled", "contact": 4}, "Contact 4's exchange is even.", "Contact 4, exchange 2: neither side had the edge. N12 held."),
	]
	var wanted := {
		LogFilter.ALL: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13],
		LogFilter.UNIT: [1, 3, 5, 7, 11, 12],
		LogFilter.CONTACTS: [3, 4, 5, 6, 7, 8, 12, 13],
		LogFilter.OBJECTIVES: [9],
		LogFilter.ORDERS: [2, 11],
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
