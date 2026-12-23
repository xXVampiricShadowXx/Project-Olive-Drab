# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of how the client fills the screen, and takes the mouse and the
## keyboard: its text sizes and full screen, the map's edges, clicks and
## drags, and the panels, in a world made up for the checks.
extends RefCounted

const Messages := preload("res://tests/messages.gd")
const Tools := preload("res://tests/tools.gd")
## The windows that every layout is checked in, each with its size of text.
const SIZES := [
	[Vector2i(3840, 2160), 2.0], [Vector2i(1920, 1080), 1.0], [Vector2i(1920, 1080), 1.5], [Vector2i(1366, 705), 1.0], [Vector2i(1280, 720), 1.0],
]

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
	var path := Tools.folder("display").path_join("display.cfg")
	var settings := DisplaySettings.new(path)
	check.call(settings.picked == 0.0 and not settings.full_screen, "at first, the text follows the screen")
	settings.pick(1.5)
	settings.toggle_full_screen()
	settings = DisplaySettings.new(path)
	check.call(settings.picked == 1.5 and settings.full_screen, "the display settings are kept")
	var config := ConfigFile.new()
	config.set_value("display", "text_size", 9.0)
	config.save(path)
	check.call(DisplaySettings.new(path).picked == 0.0, "a size not on offer follows the screen instead")
	Tools.clear(path.get_base_dir())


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
	camera.covered = [Rect2(600, 400, 590, 490)]
	check.call(camera.clear_rect() == Rect2(0, 48, 600, 852), "the view beside a panel is clear of it: %s" % camera.clear_rect())
	for point: Vector2 in [Vector2(9900, 9950), Vector2(5000, 9900), Vector2(100, 100), Vector2(5000, 5000)]:
		camera.centre_on(point, 0.5)
		var at := camera.world_to_screen(point)
		check.call(camera.clear_rect().has_point(at) and camera.shows(point), "a point shown is clear of the panel: %s" % at)
	camera.covered = [Rect2(10, 500, 1180, 390)]
	check.call(camera.clear_rect() == Rect2(0, 48, 1200, 452), "the view above a panel is clear of it: %s" % camera.clear_rect())
	# A point picked under a panel glides out from there, just far enough.
	camera.covered = []
	camera.centre_on(Vector2(5000, 5000), 1.0)
	check.call(camera.world_to_screen(Vector2(5000, 5000)).distance_to(view.get_center()) < 1.0, "without a panel, a point shown is in the middle")
	camera.covered = [Rect2(550, 400, 640, 490)]
	check.call(not camera.shows(Vector2(5000, 5000)), "a point under a panel does not show")
	camera.bring_clear(Vector2(5000, 5000))
	await tree.create_timer(1.0).timeout
	var clear := camera.world_to_screen(Vector2(5000, 5000))
	check.call(camera.shows(Vector2(5000, 5000)) and clear.x > 500.0, "it glides out from under the panel, and no further: %s" % clear)
	var still := camera.position
	camera.bring_clear(Vector2(4900, 5000))
	await tree.process_frame
	check.call(camera.position == still, "a point that shows already moves nothing")
	await _check_two_panels(camera)
	camera.covered = []
	# With something written at its foot, the view shows things above that.
	camera.foot_px = 50.0
	camera.show_all()
	var south := camera.world_to_screen(Vector2(5000, 10000)).y
	check.call(south < view.end.y - 50.0 and south > view.end.y - 100.0, "the whole map shows above the view's foot: %s" % south)
	camera.centre_on(Vector2(5000, 10000), 2.0)
	check.call(camera.shows(Vector2(5000, 10000)), "and so does a point at the map's south edge: %s" % camera.world_to_screen(Vector2(5000, 10000)))
	camera.foot_px = 0.0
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


## With a panel down the left and another at the lower right, the view
## makes the most of what they leave.
func _check_two_panels(camera: MapCamera) -> void:
	var left := Rect2(10, 58, 370, 500)
	camera.covered = [left, Rect2(650, 400, 540, 490)]
	check.call(camera.clear_rect() == Rect2(380, 48, 820, 352), "the biggest part clear of both panels: %s" % camera.clear_rect())
	# Zoomed as far as the taller of its sides allows, with room round it.
	var part := Rect2(4000, 4000, 1000, 500)
	camera.frame_part(part, 0.5)
	for corner: Vector2 in [part.position, part.end, Vector2(part.end.x, part.position.y), Vector2(part.position.x, part.end.y)]:
		check.call(camera.shows(corner), "all of a part of the map shows, clear of the panels: %s" % camera.world_to_screen(corner))
	check.call(camera.px_per_m() > 0.3 and camera.px_per_m() < 0.5, "as close as it fits: %s" % camera.px_per_m())
	camera.frame_part(Rect2(5000, 5000, 20, 20), 0.5)
	check.call(camera.px_per_m() == 0.5, "but no closer than asked: %s" % camera.px_per_m())
	# A point under the left panel goes the shortest way out: down.
	camera.centre_on(Vector2(5000, 5000), 1.0)
	var under := camera.screen_to_world(Vector2(100, 300))
	camera.bring_clear(under)
	await _tree.create_timer(1.0).timeout
	var at := camera.world_to_screen(under)
	check.call(camera.shows(under) and absf(at.x - 100.0) < 1.0 and at.y < 610.0, "a point goes the shortest way out from under a panel: %s" % at)
	# The whole map goes beside the panels where it fits there.
	camera.covered = [left]
	camera.show_all()
	at = camera.world_to_screen(Vector2(5000, 5000))
	check.call(at.distance_to(Rect2(380, 48, 820, 852).get_center()) < 1.0, "the whole map shows beside a panel: its middle is at %s" % at)
	camera.covered = [Rect2(10, 58, 600, 500)]
	camera.show_all()
	at = camera.world_to_screen(Vector2(5000, 5000))
	check.call(at.distance_to(camera.visible_rect().get_center()) < 1.0, "or across the whole view where it doesn't: its middle is at %s" % at)


## The main screen in a made-up world: the text's size, full screen, the
## unit list, the log's filters, the button that sends an order, and the
## contacts and alerts.
func check_world_screen(tree: SceneTree, map: MapData) -> void:
	_tree = tree
	var files := Tools.folder("screen")
	await _use_window(Vector2i(2560, 1440))
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("kept_in", files)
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
	await _check_guide(main, files)
	await _check_feedback(main)
	_check_waiting_clock(main, session)
	await _check_display_keys(main)
	await _check_unit_list(main, session)
	_check_log(main, session)
	_check_log_details(main, session)
	await _check_send(main, session)
	await _check_situation(main, session, map)
	await _check_card_heights(main, session)
	await _check_previewed_way(main, session, map)
	_check_crowded_units(main, session, map)
	await _check_layouts(main)
	await _check_the_end(main, session, snapshot)
	await _check_first_screen(main, files)
	main.queue_free()
	tree.root.content_scale_factor = 1.0
	await tree.process_frame
	Tools.clear(files)


## The guide opens by itself in a player's first world, until they close
## it.
func _check_guide(main: Node, files: String) -> void:
	var list: SituationList = main.get_node("Screen/SituationList")
	var guide := list.guide
	check.call(list.showing() == (["guide"] as Array[String]), "the guide opens in the first world: %s" % [list.showing()])
	check.call(guide.full_text().begins_with("Look around (1 of 6)"), "without a mission or a clock to start, it leaves those out: %s" % guide.full_text())
	check.call(not guide.was_seen(), "it is not seen until it is closed")
	_click(_button(guide, "×"))
	check.call(list.showing().is_empty() and guide.was_seen(), "the player can close it: %s" % [list.showing()])
	check.call(FileAccess.file_exists(files.path_join("guide.cfg")), "and the client remembers that")
	# In a new world of their own, it is short, and closes by itself.
	var state := _waiting_world({})
	guide.brief(state)
	main.call("_show_situation")
	check.call(guide.full_text() == "Your mission (1 of 2)\nHold the town.", "to somebody who knows it, it tells the mission: %s" % guide.full_text())
	guide.next()
	check.call(guide.full_text().begins_with("Start the clock (2 of 2)\nThe enemy waits"), "and that the clock waits: %s" % guide.full_text())
	state.take_update({"type": "update", "clock": {"now": 28800, "begun": true}}, Time.get_ticks_msec())
	await _settle()
	check.call(not guide.is_open(), "and it closes once the clock runs")


## The top bar in a world that has not begun says when it begins, or whom
## it waits for; its host has the button that starts its clock.
func _check_waiting_clock(main: Node, session: Session) -> void:
	var bar: TopBar = main.get_node("Screen/TopBar")
	var begin: Button = bar.find_children("*", "Button", true, false).filter(
		func(button: Button) -> bool: return button.text == "Start the clock"
	)[0]
	bar.show_world(_waiting_world({"begins_in_s": 7230}), "A test")
	check.call(bar.clock_text() == "D1 08:00, begins in 2 h 00 min" and not begin.visible, "a world that begins later says when: %s" % bar.clock_text())
	bar.show_world(_waiting_world({}), "A test")
	check.call(bar.clock_text() == "D1 08:00, waits for its host to begin" and not begin.visible, "or that its host starts it: %s" % bar.clock_text())
	bar.show_world(_waiting_world({}), "A test", true)
	check.call(bar.clock_text() == "D1 08:00" and begin.visible, "and its host can: %s" % bar.clock_text())
	bar.show_world(session.state, session.world_name)
	check.call(bar.clock_text().begins_with("D1 08:2") and not begin.visible, "a world that runs says the time: %s" % bar.clock_text())


## A world whose clock has not started.
static func _waiting_world(clock: Dictionary) -> WorldState:
	var snapshot := Messages.snapshot()
	snapshot.side.mission = "Hold the town."
	snapshot.view.clock = {"now": 28800, "time": "D1 08:00", "ended": false, "begun": false}.merged(clock)
	var state := WorldState.new()
	state.take_snapshot(snapshot, Time.get_ticks_msec())
	return state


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


## The log reads in plain words, with an exchange in one entry, until the
## player asks for its details.
func _check_log_details(main: Node, session: Session) -> void:
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var next := session.state.last_seq + 1
	var rolled := Messages.plain_entry(
		next, {"type": "exchange_rolled", "contact": 1}, "Contact 1, exchange 1: NATO rolled 4, Russia 2.", "Contact 1, exchange 1: your side had a narrow edge. N1 held."
	)
	rolled.to = "public"
	var delay := Messages.plain_entry(next + 1, {"type": "consequence", "contact": 1, "unit": "N1"}, "N1 loses 15 minutes (no order waiting to delay).", "")
	_update(session, {"log": [rolled, delay]})
	var plain := panel.log_text()
	check.call(plain.ends_with("Contact 1, exchange 1: your side had a narrow edge. N1 held."), "the log tells an exchange in plain words: %s" % plain.right(120))
	check.call(not plain.contains("rolled") and not plain.contains("loses 15 minutes"), "without the dice, or what another entry tells")
	var details := _button(panel, "Details")
	_click(details)
	var kept := panel.log_text()
	check.call(kept.contains("NATO rolled 4, Russia 2.") and kept.ends_with("N1 loses 15 minutes (no order waiting to delay)."), "the player can ask for the details: %s" % kept.right(120))
	check.call(not kept.contains("narrow edge") and kept.contains("The client says so."), "which take the plain words' place, and leave the client's own")
	panel.show_log(LogFilter.CONTACTS)
	check.call(panel.log_text().contains("NATO rolled 4") and not panel.log_text().contains("sets off"), "a part of the log can show its details")
	panel.show_log(LogFilter.ALL)
	_click(details)
	check.call(panel.log_text() == plain, "and the plain words come back")


## A press and release that come in the same moment, as from a script or a
## quick hand, still send the order, once; and an order that the server
## refuses shows in the log.
func _check_send(main: Node, session: Session) -> void:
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
	orders.sent(5)
	session.order_answered.emit(5, false, "there is no way there")
	var log_text := (main.get_node("Screen/SidePanel") as SidePanel).log_text()
	check.call(log_text.ends_with("Your order for N1 was refused: there is no way there."), "the log says that an order was refused, and why: %s" % log_text.right(80))


## What is going on, down the left of the map: the contacts that wait for
## the player, then the alerts, then the other contacts; and what the
## buttons there do.
func _check_situation(main: Node, session: Session, map: MapData) -> void:
	var list: SituationList = main.get_node("Screen/SituationList")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var camera: MapCamera = main.get_node("MapCamera")
	main.call("_select", "")
	check.call(list.visible and list.showing().is_empty(), "with no contact and no alert, the list is empty: %s" % [list.showing()])
	var contacts := [
		Messages.contact(2, {"next_exchange": 32000, "enemies": ["enemy 2"]}),
		Messages.contact(3, {"next_exchange": 33000}),
		Messages.contact(4, {"next_exchange": 32500, "enemies": []}),
	]
	var taken := {"type": "objective_changed", "objective": "Bridge", "kind": "bridge", "tier": "secondary", "holder": "nato", "taken_from": "russia"}
	var next := session.state.last_seq + 1
	var ended := {"order": "N5-1", "action": "move", "to": {"grid": "FE 0100 0200"}, "at": 29100, "goes_on": false, "cause": "told_to_wait", "why": "its order says to wait"}
	_update(
		session,
		{
			"units": [
				_fighting("N1", 4000.0, 3),
				_fighting("N3", 8000.0, 2, {"on_contact": {"response": "hold"}}),
				_fighting("N4", 2000.0, 4),
				_fighting("N5", 6000.0, 0, {"interrupted": ended}),
			],
			"enemies": [Messages.enemy("enemy 1", 4500.0, 5400.0, 30100), Messages.enemy("enemy 2", 8000.0, 5500.0, 30100)],
			"contacts": contacts,
			"log": [
				Messages.event_entry(next, taken),
				Messages.event_entry(next + 1, {"type": "order_returned", "order": "N3-1", "unit": "N3", "reason": "no way there"}),
			],
		}
	)
	var wanted: Array[String] = ["contact:4", "contact:3", "returned:N3-1", "stopped:N5-1", "objective:Bridge", "contact:2"]
	check.call(list.showing() == wanted, "what waits for the player comes first, the soonest at the top: %s" % [list.showing()])
	var card := list.card(3)
	check.call(card.full_text().begins_with("Contact 3\nNext exchange in "), "a contact's card says when its next exchange comes: %s" % card.full_text())
	check.call(card.full_text().contains("N1 needs an instruction\nEnemy 1: in view now, about 600 m north-east of N1"), "and who is in it: %s" % card.full_text())

	# Folded, a card stays folded as the contact goes on.
	card.fold(true)
	_update(session, {"contacts": contacts.duplicate(true)})
	check.call(list.card(3) == card and card.is_folded(), "a folded card stays folded")
	check.call(card.full_text().begins_with("Contact 3: N1\n") and card.full_text().ends_with(". N1 needs an instruction"), "and still says who waits: %s" % card.full_text())
	card.fold(false)

	# The unit in it can be picked, and the whole contact shown.
	await _settle()
	_click(_button(card, "N1"))
	check.call(panel.selected == "N1", "a unit can be picked from a contact's card: %s" % panel.selected)
	check.call(panel.card_text().contains("In contact 3. Next exchange in "), "the unit's own card says it is in contact: %s" % panel.card_text())
	check.call(panel.card_text().contains("It needs an instruction by then"), "and that it needs an instruction")
	camera.centre_on(Vector2(9000, 1000), 2.0)
	await _settle()
	_click(_button(card, "Show"))
	await _settle()
	var ends := [map.to_world(4000.0, 5000.0), map.to_world(4500.0, 5400.0)]
	check.call(ends.all(camera.shows), "the whole contact can be shown: %s" % [ends.map(camera.world_to_screen)])

	# The wheel turns the list, or zooms the map, whichever is under it.
	var zoom := camera.px_per_m()
	for at: Vector2 in [list.get_global_rect().get_center(), panel.get_global_rect().get_center()]:
		await _turn_wheel(at)
		check.call(camera.px_per_m() == zoom, "the wheel over a panel leaves the map be: %s to %s" % [zoom, camera.px_per_m()])
	await _turn_wheel(camera.clear_rect().get_center())
	check.call(camera.px_per_m() < zoom, "and over the map zooms it: %s to %s" % [zoom, camera.px_per_m()])

	# Told what to do, the unit no longer calls for the player.
	_update(session, {"units": [_fighting("N1", 4000.0, 3, {"on_contact": {"response": "attack"}})]})
	wanted = ["contact:4", "returned:N3-1", "stopped:N5-1", "objective:Bridge", "contact:2", "contact:3"]
	check.call(list.showing() == wanted, "a contact that waits for nobody goes below the alerts: %s" % [list.showing()])
	check.call(card.full_text().contains("N1: attack"), "its card has the instruction: %s" % card.full_text())
	await _settle()
	var alerts := list.find_children("*", "AlertRow", true, false)
	_click(_button(alerts[0], "×"))
	check.call(not list.showing().has("returned:N3-1") and list.showing().has("objective:Bridge"), "an alert can be put away: %s" % [list.showing()])

	# A unit that a contact left without an order says so everywhere, until
	# it has one.
	await _settle()
	_click(_button(alerts[1], "Show"))
	check.call(panel.selected == "N5", "an alert shows the unit that waits for orders: %s" % panel.selected)
	var why := "Its order to move to FE 0100 0200 ended at 08:05, because its order says to wait"
	check.call(panel.card_text().contains("%s. It waits for orders" % why), "the unit's card says why it waits: %s" % panel.card_text())
	var units: ItemList = panel.find_children("*", "ItemList", true, false)[0]
	var rows := range(units.item_count).map(units.get_item_text)
	check.call(rows.any(func(row: String) -> bool: return row.begins_with("N5") and row.ends_with(", waits for orders")), "and so does the list of units: %s" % [rows])
	_update(session, {"units": [_fighting("N5", 6000.0, 0)]})
	check.call(not list.showing().has("stopped:N5-1"), "with an order to carry out, it needs no alert: %s" % [list.showing()])

	# More alerts than there is room for wait their turn.
	var many: Array[Dictionary] = []
	for i in SituationList.MOST_ALERTS + 2:
		many.append({"key": "objective:%d" % i, "kind": "objective", "objective": str(i), "index": -1, "says": "So it is."})
	list.show_situation(session.state, many)
	var newest := "objective:%d" % (many.size() - 1)
	check.call(list.showing().size() == SituationList.MOST_ALERTS + 3 and list.showing()[1] == newest, "the newest alerts show: %s" % [list.showing()])
	var more := list.find_children("*", "Label", true, false).filter(func(label: Label) -> bool: return label.text.begins_with("and 2 more"))
	check.call(more.size() == 1, "and the list says how many more there are")

	# A contact that is over goes.
	_update(session, {"units": [_fighting("N4", 2000.0, 0)], "contacts": contacts.slice(0, 2)})
	check.call(not list.showing().has("contact:4") and list.card(4) == null, "a contact that is over leaves the list: %s" % [list.showing()])


## A contact's card is as tall as what it says, however its words and
## those of the card beside it grow and shrink.
func _check_card_heights(main: Node, session: Session) -> void:
	var list: SituationList = main.get_node("Screen/SituationList")
	# At this speed the time left to an exchange just fits on one line.
	var speed: float = session.state.world.speed
	session.state.world.speed = 600
	var fought := {
		"number": 1,
		"at": 30000,
		"edge": {"side": "nato", "clear": false},
		"units": [{"unit": "N3", "response": "hold", "effects": ["learns the enemy's strength and position"]}],
	}
	var after := {"last": fought, "near": [{"unit": "N1", "apart": "out_of_reach"}]}
	var wrong := PackedStringArray()
	for minutes in range(1, 21):
		var now := int(session.state.clock.now) + 10
		for fields: Dictionary in [{"next_exchange": now + 97}, after.merged({"next_exchange": now + 900})]:
			_update(session, {"contacts": [Messages.contact(2, fields), Messages.contact(3, {"next_exchange": now + minutes * 60})]})
			await _settle()
			for number: int in [2, 3]:
				var card := list.card(number)
				if absf(card.size.y - card.get_combined_minimum_size().y) > 0.5:
					wrong.append("%s for %s: %s" % [card.size.y, card.get_combined_minimum_size().y, card.full_text().c_escape()])
	session.state.world.speed = speed
	check.call(wrong.is_empty(), "a contact's card is as tall as its words: %d are not: %s" % [wrong.size(), "; ".join(wrong.slice(0, 3))])


## The map shows the way the server says an order takes its unit, once it
## has said so, and the orders panel what it says of it.
func _check_previewed_way(main: Node, session: Session, map: MapData) -> void:
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var overlay: WorldOverlay = main.get_node("Screen/WorldOverlay")
	var camera: MapCamera = main.get_node("MapCamera")
	session.state.takes = Messages.TAKES
	main.call("_select", "N5")
	check.call(overlay.way_of_draft().is_empty(), "no order, no way")
	orders.place(Vector2(6500.0, 4000.0))
	var ends := [Vector2(6000.0, 5000.0), Vector2(6500.0, 4000.0)]
	var on_screen := func(place: Vector2) -> Vector2: return camera.world_to_screen(map.to_world(place.x, place.y))
	check.call(Array(overlay.way_of_draft()) == ends.map(on_screen), "until the server says, the way goes straight: %s" % [overlay.way_of_draft()])
	_answer(orders, _long_preview())
	await _settle()
	var points: Array = _long_preview().route.points
	check.call(
		Array(overlay.way_of_draft()) == points.map(func(point: Array) -> Vector2: return on_screen.call(Vector2(point[1], point[2]))),
		"then it goes as the server says: %s" % [overlay.way_of_draft()]
	)
	check.call(orders.preview_text().begins_with("2.4 km: there at "), "the panel says when the unit gets there: %s" % orders.preview_text())
	orders.place(Vector2(6400.0, 4000.0))
	check.call(overlay.way_of_draft().size() == 2, "another place to go starts again")


## Answers what the orders panel last asked.
static func _answer(orders: OrdersPanel, preview: Dictionary) -> void:
	orders.asked(1)
	orders.take_preview(1, preview, "")


## A preview with something to say of everything, at length.
static func _long_preview() -> Dictionary:
	var preview := Messages.preview({"short_by_m": 210.0, "objectives": [0, 1]})
	preview.route.points = [[0.0, 6000.0, 5000.0], [1500.0, 6300.0, 4500.0], [2300.0, 6400.0, 4000.0]]
	preview.route.ground = "2.1 km on road 653, 960 m across paved ground, 370 m across open ground"
	preview.fall_back.from = {"x": 6400.0, "y": 4000.0, "grid": "FE 0640 0400"}
	preview.fall_back.why = "the place its instruction names, with no enemy reported within 500 m of it"
	return preview


## Units close together: those on the map lie over those still to come,
## and their labels keep clear of each other and of every unit.
func _check_crowded_units(main: Node, session: Session, map: MapData) -> void:
	var overlay: WorldOverlay = main.get_node("Screen/WorldOverlay")
	var camera: MapCamera = main.get_node("MapCamera")
	main.call("_select", "")
	camera.show_all()
	var here := {"x": 7000.0, "y": 2000.0, "grid": "FE 0700 0200"}
	var beside := {"x": 7000.0 + 12.0 / camera.px_per_m(), "y": 2000.0, "grid": "FE 0712 0200"}
	_update(
		session,
		{
			"units": [
				Messages.unit("N11", {"status": "on_map", "at": here}),
				Messages.unit("N12", {"status": "on_map", "at": beside}),
				Messages.unit("N13", {"status": "coming", "at": here, "arrives": 36000}),
				Messages.unit("N14", {"status": "coming", "at": {"x": 7000.0, "y": 1000.0, "grid": "FE 0700 0100"}, "arrives": 36000}),
			]
		}
	)
	var at := camera.world_to_screen(map.to_world(7000.0, 2000.0))
	var left := at - Vector2(UnitSymbol.WIDTH / 2.0 - 2.0, 0.0)
	check.call(overlay.unit_at(at) == "N12" and overlay.unit_at(left) == "N11", "a unit on the map lies over one still to come: %s, %s" % [overlay.unit_at(at), overlay.unit_at(left)])
	var labels := overlay.label_places()
	check.call(labels.has("N11") and labels.has("N12") and labels.has("N14"), "units close together have their labels: %s" % labels)
	check.call(not labels.has("N13"), "but not one still to come that lies under another")
	var rooms: Array = labels.values()
	for i in rooms.size():
		check.call(camera.visible_rect().encloses(rooms[i]), "a label keeps to the view: %s" % rooms[i])
		check.call(not rooms.slice(i + 1).any((rooms[i] as Rect2).intersects), "and clear of the others: %s" % labels)
	main.call("_select", "N11")
	check.call(overlay.unit_at(at) == "N11", "the picked one lies on top: %s" % overlay.unit_at(at))
	var gone := ["N11", "N12", "N13", "N14"].map(func(id: String) -> Dictionary: return Messages.unit(id, {"status": "left", "at": here}))
	_update(session, {"units": gone})


## At every size of screen and text, the panels keep to the screen, and
## clear of each other, with the longest order the panel can show.
func _check_layouts(main: Node) -> void:
	var display: DisplaySettings = main.call("display")
	var list: SituationList = main.get_node("Screen/SituationList")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var camera: MapCamera = main.get_node("MapCamera")
	main.call("_select", "N5")
	orders.place(Vector2(6500.0, 4000.0))
	orders.draft.response = "attack"
	orders.draft.withdraw_at = "depleted"
	orders.draft.set_withdraw_to(Vector2(5000.0, 6000.0))
	orders.refresh()
	for case: Array in SIZES:
		await _use_window(case[0])
		display.pick(case[1])
		_answer(orders, _long_preview())
		await _settle()
		var where := "%s at %s" % [case[0], case[1]]
		var screen := _tree.root.get_visible_rect()
		var on_left := list.get_global_rect()
		check.call(is_equal_approx(screen.size.x * case[1], case[0].x), "the text has the size asked for: %s, %s" % [where, screen])
		for control: Control in [list, panel, orders]:
			check.call(screen.grow(0.5).encloses(control.get_global_rect()), "%s keeps to the screen: %s, %s in %s" % [control.name, where, control.get_global_rect(), screen])
		check.call(on_left.size.x >= SituationList.LEAST_WIDTH and on_left.size.y >= 100.0, "the contacts have room: %s, %s" % [where, on_left])
		check.call(not on_left.intersects(orders.get_global_rect()), "the contacts keep clear of the orders: %s, %s and %s" % [where, on_left, orders.get_global_rect()])
		check.call(camera.visible_rect().encloses(on_left), "and of the side panel: %s, %s" % [where, on_left])
		check.call(camera.clear_rect().size.x >= 200.0 and camera.clear_rect().size.y >= 100.0, "some of the map shows beside them: %s, %s" % [where, camera.clear_rect()])
		var above := orders.get_global_rect().position.y - camera.visible_rect().position.y
		check.call(above >= 100.0, "and above the orders, to pick places on: %s, %s" % [where, above])
		var send := _button(orders, "Send order")
		check.call(orders.get_global_rect().encloses(send.get_global_rect()) and orders.size.x == OrdersPanel.WIDTH, "the orders keep their width, and the button that sends them: %s, %s" % [where, orders.get_global_rect()])
		var fields: ScrollContainer = orders.find_children("*", "ScrollContainer", true, false)[0]
		var whole: float = (fields.get_child(0) as Control).size.y
		check.call(fields.size.y >= whole - 0.5 or above < 150.0, "what they hold shows whole where there is room: %s, %s of %s" % [where, fields.size.y, whole])
	display.pick(0.0)


## Once the world ends, nothing in it waits for the player any more, and a
## card over the map says how it went, until they close it. `snapshot` is
## the one the seat got, for the world joined again.
func _check_the_end(main: Node, session: Session, snapshot: Dictionary) -> void:
	var card: SummaryCard = main.get_node("Screen/SummaryCard")
	var list: SituationList = main.get_node("Screen/SituationList")
	var panel: SidePanel = main.get_node("Screen/SidePanel")
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var bar: TopBar = main.get_node("Screen/TopBar")
	# It ends with an order half written, the guide open, and an alert.
	main.call("_select", "N5")
	list.guide.open(session.state, false)
	var returned := {"type": "order_returned", "order": "N3-2", "unit": "N3", "reason": "no way there"}
	_update(session, {"log": [Messages.event_entry(session.state.last_seq + 1, returned)]})
	check.call(orders.visible and list.showing().has("guide") and list.showing().has("returned:N3-2"), "while the world runs, a lot waits for the player: %s" % [list.showing()])
	check.call(_buttons(bar).has("Guide") and not _buttons(bar).has("Summary") and not card.visible, "and it has no summary: %s" % [_buttons(bar)])
	var contact := Messages.contact(3)
	contact.erase("next_exchange")
	var last := {"clock": {"now": 79200, "ended": true}, "contacts": [contact], "summary": Messages.summary()}
	_update(session, last)
	await _settle()
	_click(_button(card, "Share playtest"))
	await _settle()
	var feedback: FeedbackPanel = main.get_node("Screen/Feedback")
	var result := feedback._payload()
	check.call(feedback.visible and result.kind == "result" and not feedback._send.disabled, "result alone needs no typing")
	check.call(result.result.primary == 1 and result.result.points == 4 and not result.has("note") and not result.has("marks"), "the score alone has no notes or marks")
	feedback._id = feedback._result_id
	feedback._busy(true)
	feedback._answer(HTTPRequest.RESULT_SUCCESS, 202, [], JSON.stringify({"received": feedback._id}).to_utf8_buffer())
	check.call(feedback._shared and feedback._send.disabled and feedback._note.text.begins_with("A draft"), "acknowledging the result prevents a repeat and keeps a separate draft")
	_press_key(KEY_ESCAPE)
	check.call(card.visible and not feedback.visible, "closing feedback leaves the summary open")
	var wanted := PackedStringArray([
		"Your side won",
		"A test. Ended at D1 22:00.",
		"It holds every primary objective, and none is contested.",
		"Your side kept 67% of its strength and the enemy 17%: it won and preserved its force.",
		" | Your side | The enemy | Contested",
		"Primary objectives | 1 of 1 | 0 of 1 | –",
		"Secondary objectives | 0 of 1 | 1 of 1 | 1",
		"Strength kept | 67% (4 of 6 points) | 17% (1 of 6 points) | ",
		"Objectives that changed hands",
		"Bridge (secondary): taken at 09:10, lost at 12:06.",
		"Your units",
		" | At the end | Contacts | Exchanges | Strength lost | Moved",
		"N1, N1 platoon | fresh | 2 | 3 | 2 steps, 1 back | 1.2 km",
		"N2, N2 platoon | never came | – | – | – | –",
	])
	check.call(card.visible and card.full_text() == "\n".join(wanted), "a summary opens when the world ends: %s" % card.full_text())
	check.call(not orders.visible and orders.draft == null, "no order can be given any more")
	check.call(list.showing() == (["contact:3"] as Array[String]), "nothing calls for the player: %s" % [list.showing()])
	check.call(list.card(3).full_text().contains("It was still going on when the world ended"), "a contact still open says so: %s" % list.card(3).full_text())
	check.call(bar.clock_text() == "Ended at D1 22:00", "the clock says that the world has ended: %s" % bar.clock_text())
	check.call(_buttons(bar).has("Summary") and not _buttons(bar).has("Guide"), "the summary's button takes the guide's place: %s" % [_buttons(bar)])
	var units: ItemList = panel.find_children("*", "ItemList", true, false)[0]
	var rows := range(units.item_count).map(units.get_item_text)
	check.call(rows.any(func(row: String) -> bool: return row.begins_with("N2") and row.ends_with(": never came")), "the list says which units never came: %s" % [rows])
	main.call("_select", "N1")
	check.call(not orders.visible and panel.card_text().contains("In contact 3. It was still going on"), "a unit can still be looked at: %s" % panel.card_text())
	main.call("_select", "")
	check.call(panel.card_text().ends_with("to see how it stands."), "and none is asked for to give it orders: %s" % panel.card_text())

	# The player closes it, and opens it again.
	_press_key(KEY_ESCAPE)
	check.call(not card.visible, "Esc closes the summary")
	_click(_button(bar, "Summary"))
	await _settle()
	check.call(card.visible, "its button opens it again")
	_click(_button(card, "×"))
	check.call(not card.visible, "so does the cross on it close it")
	_update(session, {"clock": {"now": 79200, "ended": true}})
	check.call(not card.visible, "and it stays closed")

	# Whoever joins the world after its end sees it at once, unless the
	# server is too old to tell.
	var ended := snapshot.duplicate(true)
	ended.view.clock = {"now": 79200, "ended": true}
	for summary: Dictionary in [{}, Messages.summary()]:
		if not summary.is_empty():
			ended.view.summary = summary
		session.state.take_snapshot(ended.duplicate(true), Time.get_ticks_msec())
		session.joined.emit()
		var told := not summary.is_empty()
		check.call(card.visible == told and _buttons(bar).has("Summary") == told, "a world joined after its end shows its summary, if it has one: %s, %s" % [card.visible, _buttons(bar)])
		check.call(list.showing().is_empty(), "and no guide: %s" % [list.showing()])
	await _check_summary_layouts(main, session)


## The player can bookmark an event without opening the form, then decide
## what to send. These checks never contact the feedback service.
func _check_feedback(main: Node) -> void:
	var panel: FeedbackPanel = main.get_node("Screen/Feedback")
	var bar: TopBar = main.get_node("Screen/TopBar")
	_press_key(KEY_F8)
	await _settle()
	check.call(not panel.visible and _buttons(bar).has("Feedback (1)"), "F8 marks without taking the map away")
	_click(_button(bar, "Feedback (1)"))
	await _settle()
	check.call(panel.visible and panel._send.disabled and not panel._tabs[0].visible, "no mid-game result or blank bug")
	var display: DisplaySettings = main.call("display")
	for case: Array in SIZES:
		await _use_window(case[0])
		display.pick(case[1])
		await _settle()
		var bounds := _tree.root.get_visible_rect().grow(0.5)
		check.call(bounds.encloses(panel._closed.get_global_rect()) and bounds.encloses(panel._send.get_global_rect()), "feedback fits at %s, %s" % [bounds, panel._send.get_global_rect()])
		check.call(panel._scroll.get_global_rect().grow(0.5).encloses(panel._include.get_global_rect()), "the context checkbox shows whole at %s" % bounds)
		check.call(bounds.encloses(_button(bar, "Leave").get_global_rect()), "the top bar still fits at %s" % bounds)
	await _use_window(Vector2i(2560, 1440))
	display.pick(0.0)
	await _settle()
	panel._steps.text = "I opened the log."
	panel._note.text = "The same change showed twice."
	panel._refresh()
	check.call(panel._send.disabled, "a finding needs an expectation too")
	panel._expected.text = "One change to the unit."
	for kind: String in PlaytestReport.FINDINGS:
		panel._choose(kind)
		var report := panel._payload()
		check.call(not panel._send.disabled and report.has("steps") and report.has("expected") and report.has("marks"), "actionable %s" % kind)
		check.call(not report.has("result") and not report.has("seat"), "no result or seat in a live report")
	panel._include.button_pressed = false
	check.call(not panel._payload().has("marks"), "the player can keep the context local")
	panel._choose("idea")
	check.call(not panel._payload().has("steps") and not panel._send.disabled, "ideas need only the idea")
	panel._note.text = "x".repeat(PlaytestReport.NOTE_LIMIT + 1)
	panel._refresh()
	check.call(panel._send.disabled, "overlong answers stay local")
	panel._note.text = "Show the unit's strength in the log."
	panel._busy(true)
	panel._id = "a".repeat(32)
	panel._answer(HTTPRequest.RESULT_SUCCESS, 202, [], '{"received":"someone-else"}'.to_utf8_buffer())
	check.call(not panel._sending and panel._note.text != "" and panel._status.text.contains("Retry"), "a wrong receipt keeps the draft")
	panel._busy(true)
	panel._answer(HTTPRequest.RESULT_SUCCESS, 202, [], JSON.stringify({"received": panel._id}).to_utf8_buffer())
	check.call(not panel._sending and panel._note.text == "" and panel._marks.size() == 1, "only shared marks clear when a receipt arrives")
	_press_key(KEY_ESCAPE)
	check.call(not panel.visible, "Esc returns to play")
	panel._clear()
	panel._kind = ""
	var state := WorldState.new()
	state.clock = {"now": 120}
	state.world = {"name": "private world"}
	state.seat = {"name": "private seat", "side": "nato"}
	state.entries = [
		{"at": 60, "seq": 1, "event": {"type": "move_ordered", "unit": "N5", "to": "private destination"}},
		{"at": 120, "seq": 2, "event": {"type": "exchange_rolled", "contact": 14, "number": 4}},
		{"at": 120, "seq": 3, "text": "private log", "event": {"type": "consequence", "unit": "N5", "contact": 14, "came": {"type": "losses", "from": "broken", "to": "broken"}}},
	]
	state.last_seq = 3
	var saved := PlaytestReport.mark(state, "N5")
	var data := PlaytestReport.capture(state, true)
	data.marks = [saved]
	check.call(saved.contact == 14 and saved.exchange == 4 and saved.changes[0].after == "broken" and saved.actions[0].seq == 1, "mark ties the exchange to the recent action and strength change")
	check.call(not JSON.stringify(data).contains("private"), "names, raw logs and destinations stay local")
	var folder := Tools.folder("feedback")
	var path := folder.path_join("marks.cfg")
	panel.join(state, true, path)
	var receipt := panel._result_id
	panel.open("N5")
	panel._steps.text = "I inspected N5."
	panel._note.text = "Two entries said broken."
	panel._expected.text = "One entry about lost strength."
	var original := panel._submission()
	panel._busy(true)
	panel.hide()
	panel._failed(0)
	state.clock.now = 600
	panel.open("N1")
	check.call(panel._submission() == original and panel._send.text == "Retry report", "a new time and selection cannot alter a failed submission or its receipt")
	state.clock.ended = true
	state.summary = Messages.summary()
	panel.open("", true)
	check.call(panel._submission().id == receipt, "the result has a separate receipt")
	panel._answer(HTTPRequest.RESULT_SUCCESS, 202, [], JSON.stringify({"received": receipt}).to_utf8_buffer())
	panel._choose("bug")
	check.call(panel._submission() == original, "sharing the result leaves the unconfirmed report intact")
	panel._note.text = "A different observation."
	var edited := panel._submission()
	check.call(edited.id != original.id and edited.at == 600 and edited.note == panel._note.text, "an explicit edit starts a new submission")
	panel.hide()
	state.clock = {"now": 120}
	state.summary = {}
	for i in 5:
		state.clock.now += 1
		panel.mark("N5")
	panel.join(state, true, path)
	check.call(panel._marks.size() == 3 and panel._marks[0].at == 123 and panel._result_id == receipt, "the last three marks and receipt survive a return")
	panel.join((main.get_node("Session") as Session).state, false, "")
	check.call(panel._marks.is_empty() and panel._result_id != receipt, "a different session starts fresh")
	panel.open()
	panel._note.text = "A draft to keep separate from the result."
	panel.hide()
	Tools.clear(folder)


## The summary of a long day keeps to the map's part of the screen at every
## size of screen and text, off the scale bar, and shows whole where there
## is room.
func _check_summary_layouts(main: Node, session: Session) -> void:
	var card: SummaryCard = main.get_node("Screen/SummaryCard")
	var display: DisplaySettings = main.call("display")
	var camera: MapCamera = main.get_node("MapCamera")
	var body: ScrollContainer = card.find_children("*", "ScrollContainer", true, false)[0]
	var gaps: float = 2.0 * (main.get_script() as Script).get_script_constant_map().GAP
	var units: Array = session.state.summary.units
	var changed: Array = session.state.summary.result.changed
	for i in 8:
		units.append(units[0])
		changed.append(changed[0])
	card.open(session.state)
	var whole_in := 0
	for case: Array in SIZES:
		await _use_window(case[0])
		display.pick(case[1])
		await _settle()
		var where := "%s at %s" % [case[0], case[1]]
		var whole := card.get_global_rect()
		var view := camera.visible_rect()
		view.size.y -= MapOverlay.SCALE_PX
		check.call(view.grow(0.5).encloses(whole), "the summary keeps to the map: %s, %s in %s" % [where, whole, view])
		check.call(whole.size.x == minf(SummaryCard.WIDTH, view.size.x - gaps), "with the width it wants, if there is room: %s, %s" % [where, whole])
		check.call(absf(whole.get_center().x - view.get_center().x) <= 1.0, "in its middle: %s, %s in %s" % [where, whole, view])
		var inside: float = (body.get_child(0) as Control).size.y
		var fits := view.size.y - (whole.size.y - body.size.y) >= inside + gaps
		check.call(body.size.y >= inside - 0.5 if fits else body.size.y >= SummaryCard.LEAST_BODY, "it shows whole where there is room: %s, %s of %s" % [where, body.size.y, inside])
		check.call(whole.encloses(_button(card, "×").get_global_rect()), "and can be closed: %s" % where)
		whole_in += 1 if fits else 0
	check.call(whole_in > 0 and whole_in < SIZES.size(), "some of the screens have room for all of it, and some don't: %d" % whole_in)
	display.pick(0.0)


## The first screen, with worlds to go on with, seats to take again and a
## lot to say, keeps to the screen at every size of screen and text.
func _check_first_screen(main: Node, files: String) -> void:
	var display: DisplaySettings = main.call("display")
	var join: JoinScreen = main.get_node("Screen/JoinScreen")
	var solo := SoloWorlds.new(files.path_join("solo"))
	var store := SeatStore.new(files.path_join("seats.cfg"))
	for i in 5:
		var folder := solo.new_folder()
		DirAccess.make_dir_recursive_absolute(folder)
		solo.remember(folder, {"world": "Sejny, a whole day", "side": "nato" if i % 2 == 0 else "russia", "began": 1000000, "ends": 4000000000 if i > 0 else 1050400})
		store.remember("ws://100.64.0.%d:7820" % i, "token", {"name": "NATO 1", "side": "nato"}, "Sejny, a whole day", "Alex")
	main.set("_store", store)
	main.call("leave", "")
	check.call(not (main.get_node("Screen/SummaryCard") as SummaryCard).visible, "the summary goes when the player leaves")
	var long := "Another version of Olive Drab made this world, and this one makes something else of what has happened in it. You can go on anyway: its past is then as this version has it, and some things may stand otherwise than you left them."
	for case: Array in SIZES:
		await _use_window(case[0])
		display.pick(case[1])
		for status: String in ["", long]:
			join.show_status(status)
			await _settle()
			var where := "%s at %s" % [case[0], case[1]]
			var screen := _tree.root.get_visible_rect()
			var whole := join.get_global_rect()
			check.call(screen.encloses(whole), "the first screen keeps to the screen: %s, %s in %s" % [where, whole, screen])
			check.call(whole.size.x == JoinScreen.WIDTH, "and to its width: %s, %s" % [where, whole])
			for begins: String in ["Start a new day", "Go on", "Join", "Take it again", "Display"]:
				check.call(whole.encloses(_button(join, begins).get_global_rect()), "with %s on it: %s" % [begins, where])
			for list: ScrollContainer in join.find_children("*", "ScrollContainer", true, false):
				check.call(list.size.y >= 100.0, "its lists have room: %s, %s" % [where, list.size])
	display.pick(0.0)


## Sends the main screen an update of the made-up world.
func _update(session: Session, parts: Dictionary) -> void:
	var update := {"type": "update", "clock": {"now": int(session.state.clock.now) + 10}}
	update.merge(parts, true)
	session.changed.emit(session.state.take_update(update, Time.get_ticks_msec()))


## A unit of the side's in a contact, or in none for 0, 5 km north of the
## map's south edge.
static func _fighting(id: String, x: float, contact: int, fields := {}) -> Dictionary:
	var unit := Messages.unit(id, {"status": "on_map", "at": {"x": x, "y": 5000.0, "grid": "FE 0000 0500"}})
	if contact > 0:
		unit.contact = float(contact)
	unit.merge(fields, true)
	return unit


## Waits until everything on the screen has its place.
func _settle() -> void:
	for i in 4:
		await _tree.process_frame


## A button that shows, by how its text begins.
func _button(within: Control, begins: String) -> Button:
	for button: Button in within.find_children("*", "Button", true, false):
		if button.is_visible_in_tree() and button.text.begins_with(begins):
			return button
	check.call(false, "there is a button that begins %s" % begins)
	return Button.new()


## What the buttons say that show.
static func _buttons(within: Control) -> Array[String]:
	var said: Array[String] = []
	for button: Button in within.find_children("*", "Button", true, false):
		if button.is_visible_in_tree():
			said.append(button.text)
	return said


func _click(button: Button) -> void:
	var at := button.get_global_rect().get_center()
	_move_mouse(at)
	_press(at, MOUSE_BUTTON_LEFT, true)
	_press(at, MOUSE_BUTTON_LEFT, false)


## Turns the wheel one step towards the player at a point, and waits for
## what comes of it.
func _turn_wheel(at: Vector2) -> void:
	_move_mouse(at)
	_press(at, MOUSE_BUTTON_WHEEL_DOWN, true)
	_press(at, MOUSE_BUTTON_WHEEL_DOWN, false)
	await _tree.create_timer(0.5).timeout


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
