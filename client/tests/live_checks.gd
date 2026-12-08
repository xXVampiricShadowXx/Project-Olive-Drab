# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks against a world a server is serving, run when two environment
## variables name it: OLIVE_DRAB_TEST_SERVER, its address, and
## OLIVE_DRAB_TEST_INVITE, an invite code for a seat in it. CI serves a
## Sejny day at an hour of world time each second, as client/README.md
## shows, and runs these against it.
##
## The client joins with the invite and takes in every update until the
## world ends. Then it takes the seat again with its token, from the start
## of the log: the view it built up bit by bit must be the fresh
## snapshot's. Last, the main screen takes the seat and shows the world.
extends RefCounted

const SERVER := "OLIVE_DRAB_TEST_SERVER"
const INVITE := "OLIVE_DRAB_TEST_INVITE"
## The seats file the main screen keeps in these checks, which they
## remove.
const SEATS := "user://check-live-seats.cfg"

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
	first.changed.connect(func(_what: Dictionary) -> void: heard.updates += 1)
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

	# The world runs to its end while the client takes in its updates.
	await _until(tree, func() -> bool: return bool(state.clock.get("ended", false)) or heard.left != "", 120.0)
	check.call(state.clock.get("ended", false), "the world runs to its end: %s" % heard.left)
	check.call(heard.updates > 10, "updates came: %d" % heard.updates)
	check.call(state.lost_entries == 0, "no log entry is lost")
	check.call(state.now(Time.get_ticks_msec()) == float(state.world.end), "the clock stops at the world's end")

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


## The view built from the snapshot and every update is the fresh
## snapshot's.
func _compare(built: WorldState, fresh: WorldState) -> void:
	check.call(built.units == fresh.units, "the units built up are the snapshot's")
	check.call(_by_label(built.enemies) == _by_label(fresh.enemies), "the enemy reports built up are the snapshot's")
	check.call(built.holds == fresh.holds, "who holds the objectives is the snapshot's")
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
	DirAccess.remove_absolute(ProjectSettings.globalize_path(SEATS))
	tree.root.size = Vector2i(1600, 900)
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("seat_store_path", SEATS)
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
		check.call(overlay.unit_at(at) != "", "a unit on the map is found under the pointer")
		panel.select(str(own.id))
		await tree.process_frame
		check.call(panel.selected == own.id, "a unit can be picked")
	var kept := SeatStore.new(SEATS).seats()
	check.call(kept.size() == 1 and kept[0].token == token, "the seat is kept to take again")
	main.call("leave", "")
	await tree.process_frame
	check.call(not main.call("playing") and (main.get_node("Screen/JoinScreen") as JoinScreen).visible, "leaving goes back to the join screen")
	main.queue_free()
	await tree.process_frame
	DirAccess.remove_absolute(ProjectSettings.globalize_path(SEATS))


## Waits for a condition, up to a time limit in seconds.
func _until(tree: SceneTree, condition: Callable, limit: float) -> void:
	var give_up := Time.get_ticks_msec() + int(limit * 1000.0)
	while not condition.call() and Time.get_ticks_msec() < give_up:
		await tree.process_frame
