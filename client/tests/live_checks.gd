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
## fresh snapshot's. Last, the main screen takes the seat, and shows the
## ended world and how it went, and the server refuses an order for it.
extends RefCounted

const Tools := preload("res://tests/tools.gd")
const SERVER := "OLIVE_DRAB_TEST_SERVER"
const INVITE := "OLIVE_DRAB_TEST_INVITE"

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
	await Tools.until(tree, func() -> bool: return heard.joined or heard.left != "", 30.0)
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
	await Tools.until(tree, func() -> bool: return bool(state.clock.get("ended", false)) or heard.left != "", 120.0)
	check.call(state.clock.get("ended", false), "the world runs to its end: %s" % heard.left)
	check.call(heard.updates > 10, "updates came: %d" % heard.updates)
	check.call(state.lost_entries == 0, "no log entry is lost")
	check.call(state.now(Time.get_ticks_msec()) == float(state.world.end), "the clock stops at the world's end")
	check.call(odd.is_empty(), "the view held together after every update: %s" % [odd.keys().slice(0, 10)])
	check.call(not fights.is_empty() and (fights.values().max() as int) > 0, "the side's units met the enemy, and had exchanges: %s" % fights)
	check.call(previews.answers > 10, "the server said what orders would do, all day: %d answers to %d questions" % [previews.answers, asked.size()])
	_check_summary(state)
	_check_plain_words(state)

	# Taken again from the start of the log, the seat's snapshot is what the
	# client built up.
	var second := Session.new()
	tree.root.add_child(second)
	await tree.process_frame
	var again := {"joined": false}
	second.joined.connect(func() -> void: again.joined = true)
	second.join_with_token(address, first.token)
	await Tools.until(tree, func() -> bool: return again.joined, 30.0)
	check.call(again.joined, "the seat is taken again with its token")
	if again.joined:
		_compare(state, second.state)
	await Tools.until(tree, func() -> bool: return heard.left != "", 10.0)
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
	await Tools.until(tree, func() -> bool: return answers.has(move) and answers.has(wrong), 30.0)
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
	await Tools.until(tree, about_it, 30.0)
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
	await Tools.until(tree, func() -> bool: return answers.has(instructions), 30.0)
	check.call((answers.get(instructions, [false, "no answer"]) as Array)[0], "the server takes new instructions alone: %s" % [answers.get(instructions)])
	await Tools.until(tree, func() -> bool: return state.unit(str(own.id)).get("after_contact", "") == "go_on", 30.0)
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
	await Tools.until(tree, func() -> bool: return heard.has(asked), 30.0)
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
## one each time: to go to an objective, to stand, or to leave the map.
func _ask_something(session: Session, turn: int, asked: Dictionary) -> void:
	var state := session.state
	var on_map: Array = state.units.filter(func(own: Dictionary) -> bool: return own.get("status") == "on_map")
	if on_map.is_empty():
		return
	var draft := OrderDraft.for_unit(on_map[turn % on_map.size()], state.takes)
	var ways: Array = state.side.get("ways", [])
	if turn % 7 == 0:
		draft.stand(["hold", "observe", "reorganize"][turn % 3])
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
		if ["<null>", "_", "{", "%s", "%d"].any(line.contains):
			bad.append("the player reads: %s" % line)
	return bad


## The summary that the server sends as the world ends agrees with the
## rest of the seat's view.
func _check_summary(state: WorldState) -> void:
	check.call(not state.summary.is_empty(), "the world's end comes with a summary")
	if state.summary.is_empty():
		return
	var units: Array = state.summary.units
	check.call(units.map(func(day: Dictionary) -> String: return day.unit) == Array(state.unit_ids()), "it tells of each of the side's units: %s" % [units])
	check.call(units.any(func(day: Dictionary) -> bool: return day.exchanges > 0 and day.contacts > 0), "some of which fought")
	check.call(units.any(func(day: Dictionary) -> bool: return day.moved_m > 1000), "and some of which moved")
	var result: Dictionary = state.summary.result
	var counted := {"total": 0, "held": 0, "enemy": 0}
	for tier: Dictionary in result.tiers:
		for part: String in counted:
			counted[part] += int(tier[part])
	var held := range(state.objectives.size()).filter(func(i: int) -> bool: return state.hold_of(i).holder == "own").size()
	var expected := {"total": state.objectives.size(), "held": held, "enemy": state.objectives.size() - held}
	check.call(counted == expected, "it counts who holds the objectives: %s, not %s" % [counted, expected])
	var said := PackedStringArray([result.title, result.why])
	said.append_array(PackedStringArray(result.conditions))
	for change: Dictionary in result.get("changed", []):
		check.call(int(change.objective) < state.objectives.size(), "an objective that changed hands is one of the side's: %s" % change)
		said.append(str(change.how))
	check.call(_badly_said(said).is_empty(), "its words are for the player: %s" % [_badly_said(said)])


## Every entry of the log has plain words, or leaves its telling to
## another, as each step of an exchange does.
func _check_plain_words(state: WorldState) -> void:
	var said := PackedStringArray()
	var without := 0
	for entry: Dictionary in state.entries:
		if not entry.has("plain"):
			without += 1
		elif entry.plain != "":
			said.append(str(entry.plain))
	check.call(without == 0, "every log entry has plain words: %d have none" % without)
	check.call(said.size() > 20 and said.size() < state.entries.size(), "some of them for more than one entry: %d for %d" % [said.size(), state.entries.size()])
	check.call(_badly_said(said).is_empty(), "they are for the player: %s" % [_badly_said(said).slice(0, 5)])
	var machinery := Array(said).filter(func(line: String) -> bool: return line.contains("rolled") or line.contains("no order waiting"))
	check.call(machinery.is_empty(), "and leave the engine's workings out: %s" % [machinery.slice(0, 5)])


## The view built from the snapshot and every update is the fresh
## snapshot's.
func _compare(built: WorldState, fresh: WorldState) -> void:
	check.call(built.units == fresh.units, "the units built up are the snapshot's")
	check.call(_by_label(built.enemies) == _by_label(fresh.enemies), "the enemy reports built up are the snapshot's")
	check.call(built.holds == fresh.holds, "who holds the objectives is the snapshot's")
	check.call(built.contacts == fresh.contacts, "the contacts built up are the snapshot's")
	check.call(built.summary == fresh.summary, "the summary is the snapshot's")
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
	var files := Tools.folder("live")
	tree.root.size = Vector2i(1600, 900)
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("kept_in", files)
	tree.root.add_child(main)
	await tree.process_frame
	main.call("join_with_token", address, token, "Checks")
	await Tools.until(tree, func() -> bool: return main.call("playing"), 30.0)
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
	await _check_ended_world(tree, main, overlay.state)
	var kept := SeatStore.new(files.path_join("seats.cfg")).seats()
	check.call(kept.size() == 1 and kept[0].token == token, "the seat is kept to take again")
	main.call("leave", "")
	await tree.process_frame
	check.call(not main.call("playing") and (main.get_node("Screen/JoinScreen") as JoinScreen).visible, "leaving goes back to the first screen")
	main.queue_free()
	await tree.process_frame
	Tools.clear(files)


## A world that has ended, on the main screen: its summary opens by itself,
## no unit can be given orders, and the server refuses an order for one all
## the same, and to say what it would do.
func _check_ended_world(tree: SceneTree, main: Node, state: WorldState) -> void:
	var summary: SummaryCard = main.get_node("Screen/SummaryCard")
	check.call(summary.visible, "a world that has ended shows its summary")
	var said := summary.full_text().split("\n")
	check.call(said[0] == str((state.summary.result as Dictionary).title), "which says how it went: %s" % said[0])
	check.call(_badly_said(said).is_empty(), "in words for the player: %s" % [_badly_said(said)])
	for own: Dictionary in state.units:
		check.call(Array(said).any(func(line: String) -> bool: return line.begins_with("%s, " % own.id)), "and what became of %s" % own.id)
	check.call(not (main.get_node("Screen/OrdersPanel") as OrdersPanel).visible, "a unit picked in it gets no orders")
	var session: Session = main.get_node("Session")
	var answers := {}
	session.order_answered.connect(func(number: int, _taken: bool, text: String) -> void: answers[number] = text)
	session.preview_answered.connect(func(number: int, _preview: Dictionary, reason: String) -> void: answers[number] = reason)
	var order := {"unit": state.unit_ids()[0], "action": "hold"}
	var given := session.send_order(order)
	var asked := session.ask_preview(order)
	await Tools.until(tree, func() -> bool: return answers.has(given) and answers.has(asked), 30.0)
	check.call(str(answers.get(given, "")).contains("ended"), "the server refuses an order for it: %s" % answers.get(given))
	check.call(str(answers.get(asked, "")).contains("ended"), "and to say what it would do: %s" % answers.get(asked))
	# Every contact still open at the end has its card.
	var list: SituationList = main.get_node("Screen/SituationList")
	for contact: Dictionary in state.contacts:
		var card := list.card(int(contact.id))
		check.call(card != null and card.full_text().begins_with("Contact %d" % int(contact.id)), "contact %d has a card" % int(contact.id))
	var cards := list.showing().filter(func(key: String) -> bool: return key.begins_with("contact:"))
	check.call(cards.size() == state.contacts.size(), "and no other contact has one: %s" % [list.showing()])
