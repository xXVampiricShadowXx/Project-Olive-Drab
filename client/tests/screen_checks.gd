# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of how the client fills the screen, and takes the mouse and the
## keyboard: its text sizes and full screen, the map's edges, clicks and
## drags, and the panels, in a world made up for the checks.
extends RefCounted

const Messages := preload("res://tests/messages.gd")
## The display settings and the seats file these checks write, and
## remove.
const DISPLAY := "user://check-display.cfg"
const SEATS := "user://check-screen-seats.cfg"

var check: Callable
var _tree: SceneTree


func _init(check_with: Callable) -> void:
	check = check_with


func run() -> void:
	_check_text_sizes()
	_check_display_kept()


## The size of text that fits a window, and what the screen asks for.
func _check_text_sizes() -> void:
	# A window's size, the scale wanted, and the size that comes of it.
	var cases := [
		[Vector2(1920, 1080), 1.0, 1.0],
		[Vector2(2560, 1440), 1.25, 1.25],
		[Vector2(2560, 1440), 1.4999, 1.5],
		[Vector2(1920, 1080), 2.0, 1.5],
		[Vector2(3840, 2160), 2.0, 2.0],
		[Vector2(3840, 2160), 1.1, 1.0],
		[Vector2(800, 600), 2.0, 1.0],
	]
	for case: Array in cases:
		var made := DisplaySettings.size_for(case[0], case[1])
		check.call(made == case[2], "a %s window at %s shows text at %s, not %s" % [case[0], case[1], case[2], made])
	check.call(DisplaySettings.biggest_for(Vector2(7680, 4320)) == 3.0, "a huge window has room for the biggest text")
	check.call(DisplaySettings.size_text(1.25) == "125%", "a text size reads as a percentage")


func _check_display_kept() -> void:
	_forget_files()
	var settings := DisplaySettings.new(DISPLAY)
	check.call(settings.picked == 0.0 and not settings.full_screen, "at first, the text follows the screen")
	settings.pick(1.5)
	settings.toggle_full_screen()
	settings = DisplaySettings.new(DISPLAY)
	check.call(settings.picked == 1.5 and settings.full_screen, "the display settings are kept")
	var config := ConfigFile.new()
	config.set_value("display", "text_size", 9.0)
	config.save(DISPLAY)
	check.call(DisplaySettings.new(DISPLAY).picked == 0.0, "a size not on offer follows the screen instead")
	_forget_files()


## The view of the map: it keeps to the map's edges, and tells clicks
## from drags.
func check_camera(tree: SceneTree) -> void:
	_tree = tree
	await _use_window(Vector2i(1600, 900))
	var camera := MapCamera.new()
	tree.root.add_child(camera)
	camera.make_current()
	camera.frame_map(Vector2(10000, 10000))
	camera.view_rect = Rect2(0, 48, 1200, 852)
	await tree.process_frame
	# Each corner, close up: the view stops a little past it.
	var room := MapCamera.EDGE_ROOM_PX
	var view := camera.visible_rect()
	var wanted := {
		Vector2(0, 0): view.position + Vector2(room, room),
		Vector2(10000, 0): Vector2(view.end.x - room, view.position.y + room),
		Vector2(0, 10000): Vector2(view.position.x + room, view.end.y - room),
		Vector2(10000, 10000): view.end - Vector2(room, room),
	}
	for corner: Vector2 in wanted:
		camera.centre_on(corner, 2.0)
		var at := camera.world_to_screen(corner)
		check.call(at.distance_to(wanted[corner]) < 1.0, "the view stops at the map's corner %s, at %s, not %s" % [corner, wanted[corner], at])
	# A panel over the view's lower right: a point shown comes in the part
	# left clear, beside the panel or above it, at the map's edges too.
	camera.covered = Rect2(600, 400, 590, 490)
	check.call(camera.clear_rect() == Rect2(0, 48, 600, 852), "the view beside a panel is clear of it: %s" % camera.clear_rect())
	for point: Vector2 in [Vector2(9900, 9950), Vector2(5000, 9900), Vector2(100, 100), Vector2(5000, 5000)]:
		camera.centre_on(point, 0.5)
		var at := camera.world_to_screen(point)
		check.call(camera.clear_rect().has_point(at) and camera.shows(point), "a point shown is clear of the panel: %s" % at)
	camera.covered = Rect2(10, 500, 1180, 390)
	check.call(camera.clear_rect() == Rect2(0, 48, 1200, 452), "the view above a panel is clear of it: %s" % camera.clear_rect())
	# A point picked under a panel glides out from there, just far enough.
	camera.covered = Rect2()
	camera.centre_on(Vector2(5000, 5000), 1.0)
	check.call(camera.world_to_screen(Vector2(5000, 5000)).distance_to(view.get_center()) < 1.0, "without a panel, a point shown is in the middle")
	camera.covered = Rect2(550, 400, 640, 490)
	check.call(not camera.shows(Vector2(5000, 5000)), "a point under a panel does not show")
	camera.bring_clear(Vector2(5000, 5000))
	await tree.create_timer(1.0).timeout
	var clear := camera.world_to_screen(Vector2(5000, 5000))
	check.call(camera.shows(Vector2(5000, 5000)) and clear.x > 500.0, "it glides out from under the panel, and no further: %s" % clear)
	var still := camera.position
	camera.bring_clear(Vector2(4900, 5000))
	await tree.process_frame
	check.call(camera.position == still, "a point that shows already moves nothing")
	camera.covered = Rect2()
	camera.centre_on(Vector2(5000, 5000), 1.0)

	var heard: Array[MouseButton] = []
	camera.clicked.connect(func(_point: Vector2, button: MouseButton, _shift: bool) -> void: heard.append(button))
	var middle := view.get_center()
	# The button, how far the pointer slides while it is down, and whether
	# that is a click, and a drag.
	var cases := [
		[MOUSE_BUTTON_LEFT, 0.0, true, false],
		[MOUSE_BUTTON_LEFT, 6.0, true, false],
		[MOUSE_BUTTON_LEFT, 60.0, false, true],
		[MOUSE_BUTTON_MIDDLE, 60.0, false, true],
		[MOUSE_BUTTON_RIGHT, 0.0, true, false],
		[MOUSE_BUTTON_RIGHT, 60.0, true, false],
	]
	for case: Array in cases:
		heard.clear()
		var before := camera.position
		var slide := Vector2(case[1], 0.0)
		_move_mouse(middle)
		_press(middle, case[0], true)
		if slide != Vector2.ZERO:
			_move_mouse(middle + slide, slide, case[0])
		_press(middle + slide, case[0], false)
		var clicked := heard == ([case[0]] as Array[MouseButton])
		var dragged := not camera.position.is_equal_approx(before)
		check.call(
			clicked == case[2] and dragged == case[3],
			"button %d sliding %d px: clicked %s, dragged %s" % [case[0], int(case[1]), clicked, dragged]
		)
		camera.centre_on(Vector2(5000, 5000), 1.0)
	camera.queue_free()
	await tree.process_frame


## The main screen in a made-up world: the text's size, full screen, the
## unit list, the log's filters, and the button that sends an order.
func check_world_screen(tree: SceneTree, map: MapData) -> void:
	_tree = tree
	_forget_files()
	await _use_window(Vector2i(2560, 1440))
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("seat_store_path", SEATS)
	main.set("display_path", DISPLAY)
	tree.root.add_child(main)
	await tree.process_frame
	var session: Session = main.get_node("Session")
	var snapshot := Messages.snapshot()
	snapshot.world.frame = map.frame
	session.state.take_snapshot(snapshot, Time.get_ticks_msec())
	session.state.seat = {"name": "A Company", "side": "nato", "units": []}
	session.joined.emit()
	await tree.process_frame
	check.call(main.call("playing"), "the main screen shows a world")
	await _check_display_keys(main)
	await _check_unit_list(main, session)
	_check_log(main, session)
	await _check_send(main)
	main.queue_free()
	tree.root.content_scale_factor = 1.0
	await tree.process_frame
	_forget_files()


func _check_display_keys(main: Node) -> void:
	var display: DisplaySettings = main.call("display")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	check.call(_tree.root.content_scale_factor == 1.0, "the text starts at the screen's own scale")
	_press_key(KEY_EQUAL, KEY_CTRL)
	_press_key(KEY_EQUAL, KEY_CTRL)
	await _tree.process_frame
	check.call(display.picked == 1.5 and _tree.root.content_scale_factor == 1.5, "Ctrl and + makes the text bigger: %s" % display.picked)
	var screen := _tree.root.get_visible_rect().size
	check.call(screen.is_equal_approx(Vector2(2560, 1440) / 1.5), "everything on the screen grows with it: %s" % screen)
	check.call(is_equal_approx(panel.get_global_rect().end.x, screen.x), "the panels keep to the screen's edges")
	for i in 9:
		_press_key(KEY_KP_ADD, KEY_CTRL)
	check.call(display.picked == 2.0, "the text grows no bigger than the window has room for: %s" % display.picked)
	_press_key(KEY_MINUS, KEY_CTRL)
	check.call(display.picked == 1.75, "Ctrl and - makes the text smaller: %s" % display.picked)
	_press_key(KEY_0, KEY_CTRL)
	await _tree.process_frame
	check.call(display.picked == 0.0 and _tree.root.content_scale_factor == 1.0, "Ctrl and 0 follows the screen again")
	# With an order ready to go: Enter would send it, Alt + Enter must not.
	var sent := {"orders": 0}
	orders.send_requested.connect(func(_order: Dictionary) -> void: sent.orders += 1)
	main.call("_select", "N1")
	orders.place(Vector2(5000, 5000))
	_press_key(KEY_F11)
	check.call(display.takes_whole_screen(), "F11 takes the whole screen")
	_press_key(KEY_ENTER, KEY_ALT)
	check.call(not display.takes_whole_screen(), "Alt + Enter gives it back")
	check.call(sent.orders == 0, "and sends no order")
	_press_key(KEY_ENTER)
	check.call(sent.orders == 1, "Enter alone sends the order")


## A unit's row in the list and its place on the map say the same, and
## keep up with it.
func _check_unit_list(main: Node, session: Session) -> void:
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var overlay: WorldOverlay = main.get_node("Screen/WorldOverlay")
	var list: ItemList = panel.find_children("*", "ItemList", true, false)[0]
	var second := list.get_item_rect(1).get_center() + list.get_global_rect().position
	_move_mouse(second)
	await _tree.process_frame
	await _tree.process_frame
	check.call(panel.pointed == "N2" and overlay.hovered == {"unit": "N2"}, "a unit's row under the pointer points at the unit on the map")
	check.call(list.get_tooltip(second - list.get_global_rect().position) == "", "the list has no tip of its own to go out of date")
	_move_mouse(Vector2(600, 600))
	await _tree.process_frame
	await _tree.process_frame
	check.call(panel.pointed == "" and overlay.hovered.get("unit", "") != "N2", "and no longer once the pointer leaves")
	main.call("_select", "N1")
	check.call(panel.selected == "N1" and session.state.commands("N1"), "a unit can be picked")


## The log's filters, with the client's own lines, and a heading for each
## day.
func _check_log(main: Node, session: Session) -> void:
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var late := Messages.event_entry(5, {"type": "report"}, "N2 sees enemy 2.")
	late.at = 86400 + 60
	var update := {
		"type": "update",
		"clock": {"now": 30060},
		"log": [
			Messages.event_entry(3, {"type": "contact_report", "contact": 1, "awaiting": []}, "Contact 1: N1 meets enemy 1."),
			Messages.event_entry(4, {"type": "move_ordered", "unit": "N2"}, "N2 sets off."),
			late,
		],
	}
	session.changed.emit(session.state.take_update(update, Time.get_ticks_msec()))
	panel.note("The client says so.")
	var all := panel.log_text()
	check.call(all.begins_with("Day 1\n08:00:01  The world begins."), "the log gives the day, then each time: %s" % all.left(60))
	check.call(all.contains("Day 2\n00:01:00  N2 sees enemy 2."), "the log says when a new day comes")
	panel.show_log(LogFilter.CONTACTS)
	check.call(panel.log_text().contains("N1 meets") and not panel.log_text().contains("sets off"), "the log can show the contacts alone")
	check.call(panel.log_text().contains("The client says so."), "the client's own lines always show")
	panel.show_log(LogFilter.UNIT)
	check.call(panel.log_text().contains("N1 meets") and not panel.log_text().contains("N2 sets off"), "the log can show the picked unit alone")
	main.call("_select", "N2")
	check.call(panel.log_text().contains("N2 sets off") and not panel.log_text().contains("N1 meets"), "and another once it is picked")
	main.call("_select", "")
	check.call(panel.log_text().begins_with("Pick a unit"), "with no unit picked, it asks for one")
	panel.show_log(LogFilter.ALL)
	check.call(panel.log_text() == all, "the whole log comes back")


## A press and release that come in the same moment, as from a script or a
## quick hand, still send the order, once.
func _check_send(main: Node) -> void:
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var send: Button = orders.find_children("*", "Button", true, false).filter(
		func(button: Button) -> bool: return button.text == "Send order"
	)[0]
	main.call("_select", "N1")
	orders.place(Vector2(5000, 5000))
	await _tree.process_frame
	await _tree.process_frame
	var sent := {"orders": 0}
	orders.send_requested.connect(func(_order: Dictionary) -> void: sent.orders += 1)
	var at := send.get_global_rect().get_center()
	check.call(_tree.root.get_visible_rect().encloses(orders.get_global_rect()), "the orders panel fits the screen: %s" % orders.get_global_rect())
	for response in OrderDraft.RESPONSES:
		orders.draft.response = response
		orders.refresh()
		await _tree.process_frame
		await _tree.process_frame
		check.call(orders.size.x == OrdersPanel.WIDTH, "the orders panel keeps its width to %s: %s" % [response, orders.size.x])
	_press(at, MOUSE_BUTTON_LEFT, true)
	_press(at, MOUSE_BUTTON_LEFT, false)
	check.call(sent.orders == 1, "a quick click sends the order: %d" % sent.orders)
	check.call(orders.status_text().begins_with("Not sent"), "with no server, the panel says it did not go: %s" % orders.status_text())


## Gives the checks' window a size, as headless ones start tiny.
func _use_window(size: Vector2i) -> void:
	await _tree.process_frame
	_tree.root.size = size
	await _tree.process_frame


func _move_mouse(at: Vector2, by := Vector2.ZERO, button := MOUSE_BUTTON_NONE) -> void:
	var event := InputEventMouseMotion.new()
	event.position = at
	event.global_position = at
	event.relative = by
	if button != MOUSE_BUTTON_NONE:
		event.button_mask = (1 << (button - 1)) as MouseButtonMask
	_tree.root.push_input(event, true)


func _press(at: Vector2, button: MouseButton, down: bool) -> void:
	var event := InputEventMouseButton.new()
	event.position = at
	event.global_position = at
	event.button_index = button
	event.pressed = down
	_tree.root.push_input(event, true)


## Presses a key and lets it go, with another held if one is given.
func _press_key(key: Key, held := KEY_NONE) -> void:
	for down: bool in [true, false]:
		var event := InputEventKey.new()
		event.keycode = key
		event.ctrl_pressed = held == KEY_CTRL
		event.alt_pressed = held == KEY_ALT
		event.pressed = down
		_tree.root.push_input(event, true)


func _forget_files() -> void:
	for path: String in [DISPLAY, SEATS]:
		DirAccess.remove_absolute(ProjectSettings.globalize_path(path))
