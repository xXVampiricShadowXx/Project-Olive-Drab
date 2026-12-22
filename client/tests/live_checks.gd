# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks against a world a server is serving, run when two environment
## variables name it: OLIVE_DRAB_TEST_SERVER, its address, and
## OLIVE_DRAB_TEST_INVITE, an invite code for a seat in it. CI serves a
## Sejny day at an hour of world time each second, as client/README.md
## shows, and runs these against it.
##
## The client joins with the invite, asks what an order would do, gives it,
## and gives one the server refuses. It takes in every update until the
## world ends, looking at the view each time, and at what the server says
## other orders would do. Then it takes the seat again with its token,
## from the start of the log: the view it built up bit by bit must be the
## fresh snapshot's. Last, the main screen takes the seat, shows the world,
## and gives an order from its orders panel, which the ended world refuses.
extends RefCounted

const SERVER := "OLIVE_DRAB_TEST_SERVER"
const INVITE := "OLIVE_DRAB_TEST_INVITE"
## The seats file and the display settings the main screen keeps in these
## checks, which they remove.
const SEATS := "user://check-live-seats.cfg"
const DISPLAY := "user://check-live-display.cfg"

var check: Callable


func _init(check_with: Callable) -> void:
	check = check_with


## Whether a world was named to join.
func wanted() -> bool:
	return OS.get_environment(SERVER) != "" and OS.get_environment(INVITE) != ""


func run(tree: SceneTree) -> void:
	var address := OS.get_environment(SERVER)
	var first := Session.new()
	tree.root.add_child(first)
	await tree.process_frame
	var heard := {"joined": false, "left": "", "updates": 0}
	first.joined.connect(func() -> void: heard.joined = true)
	first.left.connect(func(reason: String) -> void: heard.left = reason)
	# What was odd in the view after an update, and the contacts seen, with
	# the exchanges in each.
	var odd := {}
	var fights := {}
	# Orders asked about and not given, by the numbers their answers carry,
	# and how many answers came.
	var asked := {}
	var previews := {"answers": 0}
	first.changed.connect(
		func(_what: Dictionary) -> void:
			heard.updates += 1
			for oddity in _oddities(first.state):
				odd[oddity] = true
			for contact: Dictionary in first.state.contacts:
				fights[int(contact.id)] = int((contact.get("last", {}) as Dictionary).get("number", 0))
			_ask_something(first, heard.updates, asked)
	)
	first.preview_answered.connect(
		func(question: int, preview: Dictionary, reason: String) -> void:
			if asked.has(question):
				previews.answers += 1
				for oddity in _preview_oddities(first.state, asked[question], preview, reason):
					odd[oddity] = true
	)
	first.join_with_invite(address, OS.get_environment(INVITE), "Checks")
	await _until(tree, func() -> bool: return heard.joined or heard.left != "", 30.0)
	check.call(heard.joined, "the client joins the served world: %s" % heard.left)
	if not heard.joined:
		first.queue_free()
		return
	var state := first.state
	check.call(state.world.get("map") == "Sejny", "the world is on the Sejny map")
	check.call(first.token != "", "the server gives a token for the seat")
	check.call(not state.units.is_empty() and not state.objectives.is_empty(), "the snapshot holds units and objectives")
	check.call(state.holds.size() == state.objectives.size(), "every objective has a holder")
	check.call(state.rules.get("exchange_minutes", 0) > 0, "the snapshot gives the rules' numbers: %s" % state.rules)
	for part: String in ["preview", "instruct", "after_contact"]:
		check.call(state.takes.has(part), "the server says that it takes %s: %s" % [part, state.takes])
	await _check_orders(tree, first)

	# The world runs to its end while the client takes in its updates.
	await _until(tree, func() -> bool: return bool(state.clock.get("ended", false)) or heard.left != "", 120.0)
	check.call(state.clock.get("ended", false), "the world runs to its end: %s" % heard.left)
	check.call(heard.updates > 10, "updates came: %d" % heard.updates)
	check.call(state.lost_entries == 0, "no log entry is lost")
	check.call(state.now(Time.get_ticks_msec()) == float(state.world.end), "the clock stops at the world's end")
	check.call(odd.is_empty(), "the view held together after every update: %s" % [odd.keys().slice(0, 10)])
	check.call(not fights.is_empty() and (fights.values().max() as int) > 0, "the side's units met the enemy, and had exchanges: %s" % fights)
	check.call(previews.answers > 10, "the server said what orders would do, all day: %d answers to %d questions" % [previews.answers, asked.size()])

	# Taken again from the start of the log, the seat's snapshot is what the
	# client built up.
	var second := Session.new()
	tree.root.add_child(second)
	await tree.process_frame
	var again := {"joined": false}
	second.joined.connect(func() -> void: again.joined = true)
	second.join_with_token(address, first.token)
	await _until(tree, func() -> bool: return again.joined, 30.0)
	check.call(again.joined, "the seat is taken again with its token")
	if again.joined:
		_compare(state, second.state)
	await _until(tree, func() -> bool: return heard.left != "", 10.0)
	check.call(heard.left.contains("refused"), "the older connection is let go: %s" % heard.left)
	second.leave()

	await _check_main_screen(tree, address, first.token, state)
	first.queue_free()
	second.queue_free()
	await tree.process_frame


## Orders go to the server in the protocol's form: a move the client
## writes is taken, and goes where the client said, by the way the server
## said before; new instructions for it leave it be; and an order for a
## unit the side lacks is refused, with the reason.
func _check_orders(tree: SceneTree, session: Session) -> void:
	var state := session.state
	if state.clock.get("ended", false):
		check.call(false, "the world is still running, to take orders")
		return
	var answers := {}
	session.order_answered.connect(func(number: int, was_taken: bool, text: String) -> void: answers[number] = [was_taken, text])
	var own := {}
	for unit: Dictionary in state.units:
		if unit.get("status") == "on_map" and not unit.has("contact"):
			own = unit
			break
	check.call(not own.is_empty() and state.objectives.size() >= 2, "a unit is on the map to order, and objectives to send it to")
	if own.is_empty() or state.objectives.size() < 2:
		return
	var draft := OrderDraft.for_unit(own, state.takes)
	var via: Dictionary = state.objectives[0].at
	var to: Dictionary = state.objectives[1].at
	draft.move_to(Vector2(via.x, via.y))
	draft.move_to(Vector2(to.x, to.y), true)
	draft.response = "hold"
	draft.withdraw_at = "depleted"
	draft.after_contact = "wait"
	var order := draft.to_order(state.world.frame)
	check.call(order.via == [via.grid] and order.to == to.grid, "the client writes grid references as the server does: %s" % [order])
	var preview := await _preview_of(tree, session, order)
	var route: Dictionary = preview.get("route", {})
	check.call(route.get("to", {}).get("grid", "") == to.grid and route.get("takes_s", 0) > 0, "the server says how the unit would go there: %s" % [preview])
	check.call(state.unit(str(own.id)).get("on_contact", {}) == own.get("on_contact", {}), "and gives the unit no order for the asking")
	var move := session.send_order(order)
	var wrong := session.send_order({"unit": "Z9", "action": "hold"})
	check.call(move > 0 and wrong > 0, "orders go while the seat is held")
	await _until(tree, func() -> bool: return answers.has(move) and answers.has(wrong), 30.0)
	var taken: Array = answers.get(move, [false, "no answer"])
	check.call(taken[0] and str(taken[1]).begins_with("%s-" % own.id), "the server takes the order, and names it: %s" % [taken])
	var refused: Array = answers.get(wrong, [true, "no answer"])
	check.call(not refused[0] and str(refused[1]).contains("Z9"), "an order for a unit the side lacks is refused: %s" % [refused])
	if not taken[0]:
		return
	# The log says what came of the order, by its name.
	var name := str(taken[1])
	var said := {}
	var about_it := func() -> bool:
		for entry: Dictionary in state.entries:
			var event: Dictionary = entry.get("event", {})
			if str(event.get("order", "")) == name:
				said.merge(event)
				return true
		return false
	await _until(tree, about_it, 30.0)
	check.call(str(said.get("type", "")) == "move_ordered", "the order moves the unit: %s" % [said])
	if said.get("type", "") == "move_ordered":
		check.call(said.to == to.grid and said.via == [via.grid], "the unit goes where the client said: %s" % [said])
	var moved := state.unit(str(own.id))
	check.call(Describe.on_contact(moved.get("on_contact", {})).begins_with("On contact: hold; withdraw when depleted"), "the order gives the unit its instruction for contact")
	check.call(moved.get("after_contact", "") == "wait", "and what to do after one: %s" % moved.get("after_contact", ""))
	_compare_routes(route, moved.get("route", {}))

	# New instructions alone: the move goes on.
	draft = OrderDraft.for_unit(moved, state.takes)
	draft.stand("instruct")
	draft.response = "attack"
	draft.after_contact = "go_on"
	var instructions := session.send_order(draft.to_order(state.world.frame))
	await _until(tree, func() -> bool: return answers.has(instructions), 30.0)
	check.call((answers.get(instructions, [false, "no answer"]) as Array)[0], "the server takes new instructions alone: %s" % [answers.get(instructions)])
	await _until(tree, func() -> bool: return state.unit(str(own.id)).get("after_contact", "") == "go_on", 30.0)
	var instructed := state.unit(str(own.id))
	check.call(
		instructed.get("after_contact", "") == "go_on" and str((instructed.get("on_contact", {}) as Dictionary).get("response", "")) == "attack",
		"which the unit has: %s" % [instructed]
	)
	# Unless the move was over by then, or a contact stopped it.
	if instructed.has("route") and not instructed.has("contact"):
		check.call((instructed.route.to as Dictionary).get("grid", "") == (moved.route.to as Dictionary).get("grid", ""), "and its move goes on: %s" % [instructed.route.to])


## What the server says an order would do, or an empty dictionary when it
## doesn't say.
func _preview_of(tree: SceneTree, session: Session, order: Dictionary) -> Dictionary:
	var heard := {}
	var take := func(question: int, preview: Dictionary, reason: String) -> void: heard[question] = [preview, reason]
	session.preview_answered.connect(take)
	var asked := session.ask_preview(order)
	check.call(asked > 0, "a question goes while the seat is held")
	await _until(tree, func() -> bool: return heard.has(asked), 30.0)
	session.preview_answered.disconnect(take)
	var answer: Array = heard.get(asked, [{}, "no answer"])
	check.call(not (answer[0] as Dictionary).is_empty(), "the server says what an order would do: %s" % answer[1])
	return answer[0]


## A unit's route is the one that the server said it would take, a moment
## before: it ends in the same place, and takes about as long.
func _compare_routes(said: Dictionary, taken: Dictionary) -> void:
	if said.is_empty() or taken.is_empty():
		return
	var points: Array = taken.points
	var took := float(taken.arrives) - float(points[0][0])
	check.call(said.to == taken.to, "the unit goes where the server said: %s, not %s" % [said.to, taken.to])
	check.call(absf(took - float(said.takes_s)) < 0.2 * float(said.takes_s) + 60.0, "it takes as long as the server said: %s s, not %s" % [said.takes_s, took])


## Asks what an order would do for one of the side's units, a different
## one each time: to go to an objective, to hold, or to leave the map.
func _ask_something(session: Session, turn: int, asked: Dictionary) -> void:
	var state := session.state
	var on_map: Array = state.units.filter(func(own: Dictionary) -> bool: return own.get("status") == "on_map")
	if on_map.is_empty():
		return
	var draft := OrderDraft.for_unit(on_map[turn % on_map.size()], state.takes)
	var ways: Array = state.side.get("ways", [])
	if turn % 7 == 0:
		draft.stand("hold")
	elif turn % 5 == 0 and not ways.is_empty():
		draft.leave_by(str((ways[turn % ways.size()] as Dictionary).name))
	else:
		var to: Dictionary = state.objectives[turn % state.objectives.size()].at
		draft.move_to(Vector2(to.x, to.y))
	var question := session.ask_preview(draft.to_order(state.world.frame))
	if question > 0:
		asked[question] = draft


## What does not hold together in what the server says an order would do:
## a way with no points or that takes no time, or something the client has
## no good words for.
func _preview_oddities(state: WorldState, draft: OrderDraft, preview: Dictionary, reason: String) -> Array[String]:
	# The world may end, or the unit leave it, before the question gets
	# there.
	if preview.is_empty():
		return _badly_said(PackedStringArray([reason]))
	var odd: Array[String] = []
	var route: Dictionary = preview.get("route", {})
	if not route.is_empty() and ((route.get("points", []) as Array).size() < 2 or float(route.get("takes_s", 0)) <= 0.0):
		odd.append("a preview's way for %s leads nowhere: %s" % [draft.unit, route])
	if draft.moves() and route.is_empty() and not preview.get("there", false) and not preview.has("comes_back"):
		odd.append("a preview of a move for %s says neither how it goes nor why not: %s" % [draft.unit, preview])
	var t := float(state.clock.now)
	var said := PackedStringArray([PreviewWords.arrival(draft, preview, t)])
	for line: Array in PreviewWords.lines(state, draft, preview, t):
		said.append(line[0])
	return odd + _badly_said(said)


## What does not hold together in the seat's view: a contact without units
## or with its next exchange in the past, a unit in a contact that is not
## open, a unit whose type the server left out, or something the client has
## no good words for.
func _oddities(state: WorldState) -> Array[String]:
	var odd: Array[String] = []
	var t := float(state.clock.now)
	var said := PackedStringArray()
	for contact: Dictionary in state.contacts:
		var name := "contact %d" % int(contact.id)
		var units := state.units_in(int(contact.id))
		if units.is_empty():
			odd.append("%s has no units" % name)
		if float(contact.get("next_exchange", t)) < t:
			odd.append("%s's next exchange is past" % name)
		for own in units:
			said.append(ContactWords.unit(state, contact, own))
		for label: String in contact.enemies:
			if state.enemy(label).is_empty():
				odd.append("%s is with %s, which nobody reported" % [name, label])
			said.append(ContactWords.enemy(state, contact, label, t))
		said.append_array(ContactWords.results(contact))
		said.append_array([ContactWords.next(state, contact, t), ContactWords.last(state, contact, t), ContactWords.near(contact)])
	for own: Dictionary in state.units:
		if own.has("contact") and state.contact(int(own.contact)).is_empty():
			odd.append("%s is in contact %d, which is not open" % [own.id, int(own.contact)])
		if state.kind_of(own).is_empty():
			odd.append("the server left out the type of %s" % own.id)
		said.append_array(Describe.unit(state, state.world.frame, own, t))
		said.append_array([Describe.recovery(state, own, t), Describe.outlook(own), Describe.interrupted(own, t)])
		if own.has("interrupted") and str((own.interrupted as Dictionary).get("why", "")) == "":
			odd.append("nobody says why %s's order went on or ended" % own.id)
	for i in state.objectives.size():
		said.append_array(Describe.objective(state, i))
	return odd + _badly_said(said)


## The lines with something in them that is not for the player to read.
static func _badly_said(said: PackedStringArray) -> Array[String]:
	var bad: Array[String] = []
	for line in said:
		if line.contains("<null>") or line.contains("_") or line.contains("{") or line.contains("%"):
			bad.append("the client says: %s" % line)
	return bad


## The view built from the snapshot and every update is the fresh
## snapshot's.
func _compare(built: WorldState, fresh: WorldState) -> void:
	check.call(built.units == fresh.units, "the units built up are the snapshot's")
	check.call(_by_label(built.enemies) == _by_label(fresh.enemies), "the enemy reports built up are the snapshot's")
	check.call(built.holds == fresh.holds, "who holds the objectives is the snapshot's")
	check.call(built.contacts == fresh.contacts, "the contacts built up are the snapshot's")
	check.call(built.kinds == fresh.kinds and built.rules == fresh.rules, "the types and the rules' numbers stay the same")
	check.call(built.light == fresh.light and built.conditions == fresh.conditions, "the light and weather are the snapshot's")
	check.call(built.clock == fresh.clock, "the clock is the snapshot's")
	check.call(built.entries.size() == fresh.entries.size(), "the log has every entry: %d of %d" % [built.entries.size(), fresh.entries.size()])
	check.call(built.entries == fresh.entries, "the log built up is the snapshot's")


func _by_label(reports: Array) -> Dictionary:
	var out := {}
	for report: Dictionary in reports:
		out[report.label] = report
	return out


## The main screen takes the seat with its token, and shows the world:
## its units in the list, its log, and its objectives' holders.
func _check_main_screen(tree: SceneTree, address: String, token: String, state: WorldState) -> void:
	_forget_files()
	tree.root.size = Vector2i(1600, 900)
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("seat_store_path", SEATS)
	main.set("display_path", DISPLAY)
	tree.root.add_child(main)
	await tree.process_frame
	main.call("join_with_token", address, token, "Checks")
	await _until(tree, func() -> bool: return main.call("playing"), 30.0)
	check.call(main.call("playing"), "the main screen takes the seat")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var bar: TopBar = main.get_node("Screen/TopBar")
	var overlay: WorldOverlay = main.get_node("Screen/WorldOverlay")
	var camera: MapCamera = main.get_node("MapCamera")
	check.call(panel.visible and bar.visible, "the world shows its bar and its panel")
	check.call(panel.unit_count() == state.units.size(), "the panel lists every unit")
	check.call(panel.log_text().contains("Sejny"), "the panel shows the log")
	check.call(camera.visible_rect().size.x == 1600.0 - SidePanel.WIDTH, "the map shows beside the panel")
	var on_map: Array = overlay.state.units.filter(func(own: Dictionary) -> bool: return own.status == "on_map")
	check.call(not on_map.is_empty(), "units are on the map at the end")
	if not on_map.is_empty():
		var own: Dictionary = on_map[0]
		var at := camera.world_to_screen(overlay.point_of(own, overlay.state.now(Time.get_ticks_msec())))
		# Units may stand together: the one drawn on top is picked.
		var under := overlay.unit_at(at)
		camera.clicked.emit(camera.screen_to_world(at), MOUSE_BUTTON_LEFT, false)
		await tree.process_frame
		check.call(under != "" and panel.selected == under, "a unit can be picked on the map")
		await _check_ended_order(tree, main, overlay.state)
	var kept := SeatStore.new(SEATS).seats()
	check.call(kept.size() == 1 and kept[0].token == token, "the seat is kept to take again")
	main.call("leave", "")
	await tree.process_frame
	check.call(not main.call("playing") and (main.get_node("Screen/JoinScreen") as JoinScreen).visible, "leaving goes back to the join screen")
	main.queue_free()
	await tree.process_frame
	_forget_files()


func _forget_files() -> void:
	for path: String in [SEATS, DISPLAY]:
		DirAccess.remove_absolute(ProjectSettings.globalize_path(path))


## The picked unit is given an order from the orders panel: a right-click
## on the map moves it there, and the ended world refuses the order, which
## the panel and the log say.
func _check_ended_order(tree: SceneTree, main: Node, state: WorldState) -> void:
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var camera: MapCamera = main.get_node("MapCamera")
	var map: MapData = (main.get_node("Screen/WorldOverlay") as WorldOverlay).map
	check.call(orders.visible and orders.draft != null and orders.draft.unit == panel.selected, "picking a unit opens its orders")
	if not orders.visible:
		return
	var objective: Dictionary = state.objectives[0].at
	camera.clicked.emit(map.to_world(objective.x, objective.y), MOUSE_BUTTON_RIGHT, false)
	check.call(orders.draft.action == "move" and orders.draft.has_to, "a right-click on the map moves the picked unit there")
	await _until(tree, func() -> bool: return orders.preview_text().begins_with("No preview"), 30.0)
	check.call(orders.preview_text().contains("ended"), "the panel says why the ended world has no preview: %s" % orders.preview_text())
	orders.send()
	await _until(tree, func() -> bool: return orders.status_text().begins_with("Refused"), 30.0)
	check.call(orders.status_text().contains("ended"), "the panel says the ended world refused the order: %s" % orders.status_text())
	check.call(panel.log_text().contains("was refused"), "the log says the order was refused")
	# Every contact still open at the end has its card.
	var list: SituationList = main.get_node("Screen/SituationList")
	for contact: Dictionary in state.contacts:
		var card := list.card(int(contact.id))
		check.call(card != null and card.full_text().begins_with("Contact %d" % int(contact.id)), "contact %d has a card" % int(contact.id))
	var cards := list.showing().filter(func(key: String) -> bool: return key.begins_with("contact:"))
	check.call(cards.size() == state.contacts.size(), "and no other contact has one: %s" % [list.showing()])


## Waits for a condition, up to a time limit in seconds.
func _until(tree: SceneTree, condition: Callable, limit: float) -> void:
	var give_up := Time.get_ticks_msec() + int(limit * 1000.0)
	while not condition.call() and Time.get_ticks_msec() < give_up:
		await tree.process_frame
