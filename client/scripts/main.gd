# SPDX-License-Identifier: AGPL-3.0-or-later
## The client's main screen: the map, and over it a world the player
## joins, as their side knows it.
##
## It opens on the first screen, over the map: the player starts a world to
## play alone, which the client then has the olive-drab program run on this
## computer, or joins one that somebody serves. Joined, it shows the side's
## units and its reports of the enemy on the map, who holds each objective,
## the world's clock, light and weather across the top, the side's units
## and log down the right, and the guide, the contacts its units are in and
## the alerts down the left. Once the world has ended, a card sums up how it
## went.
##
## Drag to pan; zoom with the mouse wheel, a touchpad's pinch, or + and
## -; Home shows the whole map again. Pointing at anything says what it
## is, and clicking a unit picks it. The orders panel gives the picked
## unit an order, and right-clicking the map moves it there. F11 or
## Alt + Enter takes the whole screen, and Ctrl with + or - makes the
## text bigger or smaller.
##
## Started with `-- --server ADDRESS --invite CODE`, and `--name NAME`
## if wanted, it joins that world at once. With `-- --solo nato`, or
## `russia`, it starts a world to play alone on that side.
extends Node2D

## How close the map comes to show a contact, in screen pixels to a metre.
const CONTACT_PX_PER_M := 0.5
## Room between the panels that stand on the map and what is beside them.
const GAP := 10.0
## The least of the map that shows above the orders panel, to pick places
## on.
const MAP_ABOVE_ORDERS := 120.0

## The folder that holds what the client keeps: the seats this player took,
## the worlds they play alone, that they saw the guide, and the display's
## settings. Checks keep theirs apart.
var kept_in := "user://"

var _map: MapData
var _store: SeatStore
var _solo: SoloWorlds
var _display: DisplaySettings
var _playing := false
## Whether the player knows that the world on show has ended.
var _over := false
var _alerts := Alerts.new()
var _feedback := FeedbackPanel.new()

@onready var _view: MapView = $MapView
@onready var _camera: MapCamera = $MapCamera
@onready var _session: Session = $Session
@onready var _local: LocalWorld = $LocalWorld
@onready var _overlay: MapOverlay = $Screen/MapOverlay
@onready var _world_overlay: WorldOverlay = $Screen/WorldOverlay
@onready var _top_bar: TopBar = $Screen/TopBar
@onready var _side_panel: SidePanel = $Screen/SidePanel
@onready var _situation: SituationList = $Screen/SituationList
@onready var _orders: OrdersPanel = $Screen/OrdersPanel
@onready var _summary: SummaryCard = $Screen/SummaryCard
@onready var _join_screen: JoinScreen = $Screen/JoinScreen
@onready var _message: Label = $Screen/Message


func _ready() -> void:
	_display = DisplaySettings.new(_kept(DisplaySettings.PATH))
	_display.apply_to(get_window())
	_top_bar.display.settings = _display
	_join_screen.display.settings = _display
	_map = MapData.find("")
	if _map.error != "":
		_top_bar.hide()
		_side_panel.hide()
		_situation.hide()
		_orders.hide()
		_join_screen.hide()
		_show_message(_map.error)
		return
	_view.setup(_map)
	_overlay.setup(_map, _camera)
	_camera.foot_px = _overlay.corner_height()
	_camera.frame_map(Vector2(_map.width_m, _map.height_m))
	_camera.make_current()
	_world_overlay.setup(_map, _camera, _overlay)
	_world_overlay.orders = _orders
	_world_overlay.side_panel = _side_panel
	_orders.resized.connect(_on_orders_moved)
	_orders.visibility_changed.connect(_on_orders_moved)
	for panel: Control in [_situation, _summary]:
		panel.resized.connect(_on_panels_moved)
		panel.visibility_changed.connect(_on_panels_moved)
	_camera.view_changed.connect(_on_view_changed)
	_camera.clicked.connect(_on_map_clicked)
	get_viewport().size_changed.connect(_on_screen_resized)
	_store = SeatStore.new(_kept(SeatStore.PATH))
	_solo = SoloWorlds.new(_kept(SoloWorlds.PATH))
	_situation.guide.path = _kept(GuideCard.PATH)
	_situation.guide.camera = _camera
	_situation.guide.orders = _orders
	_situation.guide.closed.connect(_show_situation)
	_local.serving.connect(_on_serving)
	_local.begun.connect(_on_begun)
	_local.ended.connect(_on_local_ended)
	_session.status_changed.connect(_on_status)
	_session.joined.connect(_on_joined)
	_session.changed.connect(_on_changed)
	_session.left.connect(_on_left)
	_session.order_answered.connect(_on_order_answered)
	_session.preview_answered.connect(_orders.take_preview)
	_join_screen.join_requested.connect(join_with_invite)
	_join_screen.rejoin_requested.connect(_on_rejoin_requested)
	_join_screen.forget_requested.connect(_on_forget_requested)
	_join_screen.look_requested.connect(_look_at_map)
	_join_screen.solo.start_requested.connect(play_alone)
	_join_screen.solo.go_on_requested.connect(_on_go_on_requested)
	_join_screen.solo.remove_requested.connect(_on_remove_requested)
	_top_bar.button_pressed.connect(_on_top_bar_button)
	_top_bar.begin_pressed.connect(_local.begin)
	_top_bar.guide_pressed.connect(_on_guide_pressed)
	_top_bar.summary_pressed.connect(_on_summary_pressed)
	_feedback.name = "Feedback"
	$Screen.add_child(_feedback)
	_top_bar.feedback_pressed.connect(func() -> void: _feedback.open(_side_panel.selected))
	_summary.feedback_pressed.connect(func() -> void: _feedback.open("", true))
	_feedback.marks_changed.connect(_top_bar.show_marks)
	_feedback.status_changed.connect(_top_bar.show_status)
	_feedback.visibility_changed.connect(_on_feedback_visibility)
	_side_panel.unit_picked.connect(_on_unit_picked)
	_side_panel.unit_shown.connect(_on_unit_shown)
	_orders.send_requested.connect(_on_send_requested)
	_orders.preview_requested.connect(_on_preview_requested)
	_situation.contact_shown.connect(_on_contact_shown)
	_situation.unit_picked.connect(_on_unit_picked)
	_situation.alert_shown.connect(_on_alert_shown)
	_situation.alert_dismissed.connect(_on_alert_dismissed)
	_show_join_screen("")
	_on_view_changed()
	_join_from_command_line()


## Starts a new world on this computer, to play alone on a side, `nato` or
## `russia`.
func play_alone(side: String) -> void:
	_run_alone(_solo.new_folder(), side, false, "Making your world…")


## Joins a world with an invite code from its host.
func join_with_invite(address: String, invite: String, player: String) -> void:
	_join_screen.set_busy(true)
	_session.store = _store
	_session.join_with_invite(address, invite, player)


## Takes a seat again with the token the server gave for it.
func join_with_token(address: String, token: String, player := "") -> void:
	_join_screen.set_busy(true)
	_session.store = _store
	_session.join_with_token(address, token, player)


## Leaves the world, which runs on without the player, and goes back to
## the first screen, saying why if there is a reason, as an error unless
## the player chose to. The program that ran a world of their own stops.
func leave(why := "", is_error := true) -> void:
	_session.leave()
	_local.stop()
	_show_join_screen(why, is_error)


## Whether a world is on show.
func playing() -> bool:
	return _playing


## The alerts, for checks.
func alerts() -> Alerts:
	return _alerts


## The display's settings, for checks.
func display() -> DisplaySettings:
	return _display


## The keys that change the display. They work whatever else has the
## keyboard, and go no further: Alt + Enter must not send an order.
func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if key == null or not key.pressed or key.echo:
		return
	if _feedback.visible:
		if key.keycode == KEY_ESCAPE:
			_feedback.hide()
			get_viewport().set_input_as_handled()
		return
	if key.keycode == KEY_F8 and _playing and not _session.state.ended():
		if _feedback.mark(_side_panel.selected):
			_top_bar.show_status("Marked %s for feedback." % WorldState.time_text(_session.state.now(Time.get_ticks_msec()), true))
		else:
			_top_bar.show_status("Wait until your report is sent to mark another moment.")
		get_viewport().set_input_as_handled()
		return
	# Ctrl with Alt is AltGr on Windows, which types.
	var with_command := key.is_command_or_control_pressed() and not key.alt_pressed
	match key.keycode:
		KEY_F11:
			_display.toggle_full_screen()
		KEY_ENTER, KEY_KP_ENTER when key.alt_pressed:
			_display.toggle_full_screen()
		KEY_F when key.ctrl_pressed and key.meta_pressed:
			# macOS's own keys for it.
			_display.toggle_full_screen()
		KEY_EQUAL, KEY_PLUS, KEY_KP_ADD when with_command:
			_display.step(true)
		KEY_MINUS, KEY_KP_SUBTRACT when with_command:
			_display.step(false)
		KEY_0, KEY_KP_0 when with_command:
			_display.pick(0.0)
		_:
			return
	get_viewport().set_input_as_handled()


## Where the client keeps something that is at `path` among the game's own
## files, unless [member kept_in] is another folder.
func _kept(path: String) -> String:
	return kept_in.path_join(path.trim_prefix("user://"))


func _join_from_command_line() -> void:
	var options := {}
	var args := OS.get_cmdline_user_args()
	for i in args.size() - 1:
		if args[i].begins_with("--"):
			options[args[i].trim_prefix("--")] = args[i + 1]
	if options.has("server") and options.has("invite"):
		join_with_invite(options.server, options.invite, options.get("name", ""))
	elif options.get("solo", "") in SoloPanel.SIDES:
		play_alone(options.solo)


func _on_feedback_visibility() -> void:
	_camera.set_process(not _feedback.visible)
	_camera.set_process_unhandled_input(not _feedback.visible)
	_orders.set_process_unhandled_key_input(not _feedback.visible)


func _show_join_screen(status: String, is_error := true) -> void:
	_feedback.reset()
	_playing = false
	_overlay.show_world(null)
	_world_overlay.show_world(null)
	_side_panel.hide()
	_orders.show_unit(null, {}, "")
	_alerts = Alerts.new()
	_situation.clear()
	_situation.hide()
	_summary.hide()
	_top_bar.hide()
	_join_screen.show()
	_join_screen.set_busy(false)
	_join_screen.show_seats(_store.seats())
	_join_screen.solo.show_worlds(_solo.worlds())
	_join_screen.show_status(status, is_error and status != "")
	get_window().title = "Olive Drab: %s" % _map.map_name
	_fit_view()


func _look_at_map() -> void:
	_join_screen.hide()
	_top_bar.show_map_only("The %s map" % _map.map_name)
	_top_bar.show()
	_fit_view()


func _on_joined() -> void:
	var state := _session.state
	var wrong := _map_mismatch(state)
	if wrong != "":
		leave(wrong)
		return
	_playing = true
	_join_screen.hide()
	_overlay.show_world(state)
	_world_overlay.show_world(state)
	_top_bar.show_world(state, _session.world_name, _local.running())
	# This local file keeps marks across a return to the same seat. Its
	# filename and key are never part of what goes to the team.
	var local_key := _local.folder if _local.running() else _session.token
	var path := _kept("user://feedback-%s.cfg" % local_key.sha256_text()) if local_key != "" else ""
	_feedback.join(state, _local.running(), path)
	_top_bar.show()
	_side_panel.show_world(state, _map)
	_side_panel.show()
	_orders.show_unit(state, _map.frame, "")
	_situation.clear()
	_situation.show()
	_summary.hide()
	get_window().title = "Olive Drab: %s, %s" % [_session.world_name, state.seat.get("name", "")]
	_fit_view()
	_camera.show_all()
	_over = state.ended()
	if _over:
		_tell_the_end()
		return
	_alerts = Alerts.new()
	_alerts.take_units(state, state.unit_ids())
	var guide := _situation.guide
	if not guide.was_seen():
		guide.open(state, _local.running())
	elif _local.running() and not state.begun():
		guide.brief(state)
	_show_situation()


func _on_changed(what: Dictionary) -> void:
	if not _playing:
		return
	var state := _session.state
	_side_panel.take_changes(what)
	_orders.take_changes(what)
	if state.ended() and not _over:
		_over = true
		_overlay.queue_redraw()
		_tell_the_end()
		_ask_attention()
		return
	var contact_waits := _alerts.take_entries(state, what.get("entries", []), true)
	var unit_waits := _alerts.take_units(state, state.unit_ids() if what.get("all", false) else what.get("units", []))
	if contact_waits or unit_waits:
		_ask_attention()
	_show_situation()
	if what.get("all", false) or not (what.get("holds", []) as Array).is_empty():
		_overlay.queue_redraw()
	if what.get("all", false) or what.get("light", false) or what.get("conditions", false):
		_top_bar.refresh()


## Nothing in a world that has ended waits for the player any more: what
## called for them goes, and the summary says how the world went.
func _tell_the_end() -> void:
	if _local.running():
		_solo.remember(_local.folder, {"over": true})
	_alerts = Alerts.new()
	_situation.guide.put_away()
	_orders.show_unit(_session.state, _map.frame, "")
	_top_bar.refresh()
	_show_situation()
	if not _session.state.summary.is_empty():
		_summary.open(_session.state)


func _on_left(reason: String) -> void:
	_local.stop()
	_show_join_screen(reason)


## Runs a world on this computer for the player alone; they join it once
## the program serves it.
func _run_alone(folder: String, side: String, accept_changes: bool, status: String) -> void:
	_join_screen.set_busy(true)
	_join_screen.show_status(status)
	_local.start(folder, side, accept_changes)


## The program serves the player's own world: they take its seat, as in any
## other. The seat isn't kept to take again, since the world has another
## address and another invite code each time.
func _on_serving(said: Dictionary) -> void:
	_solo.remember(_local.folder, said)
	_session.store = null
	_session.join_with_invite(str(said.get("address", "")), str(said.get("invite", "")), "")


func _on_begun(said: Dictionary) -> void:
	_solo.remember(_local.folder, said)


## The program that ran the player's own world stopped. Unless they left,
## that ends their game, or it never began.
func _on_local_ended(reason: String, changed: bool) -> void:
	if reason == "":
		return
	var what := "Your world stopped" if _playing else "Your world didn't start"
	leave("%s: %s." % [what, reason.trim_suffix(".")])
	if changed:
		_join_screen.solo.show_worlds(_solo.worlds(), _local.folder)
		_join_screen.show_status(
			"Another version of Olive Drab made this world, and this one makes something else of what has happened in it. You can go on anyway: its past is then as this version has it, and some things may stand otherwise than you left them.",
			true
		)


func _on_go_on_requested(world: Dictionary, accept_changes: bool) -> void:
	_run_alone(str(world.folder), str(world.get("side", "nato")), accept_changes, "Catching your world up with the time that has passed…")


func _on_remove_requested(world: Dictionary) -> void:
	if _local.running():
		# The player just left a world, and the program still saves it.
		_join_screen.set_busy(true)
		await _local.ended
		_join_screen.set_busy(false)
	var error := _solo.remove(str(world.folder))
	_join_screen.solo.show_worlds(_solo.worlds())
	if error == OK:
		_join_screen.show_status("The world is in your system's trash.")
	else:
		_join_screen.show_status("The world could not go in the trash: %s. Its folder is %s." % [error_string(error), ProjectSettings.globalize_path(str(world.folder))], true)


func _on_guide_pressed() -> void:
	if _situation.guide.is_open():
		_situation.guide.close()
	else:
		_situation.guide.open(_session.state, _local.running())
	_show_situation()


func _on_summary_pressed() -> void:
	if _summary.visible:
		_summary.hide()
	else:
		_summary.open(_session.state)


func _on_status(text: String) -> void:
	_top_bar.show_status(text)
	if not _playing:
		_join_screen.show_status(text)


func _on_rejoin_requested(seat: Dictionary) -> void:
	join_with_token(str(seat.get("address", "")), str(seat.get("token", "")), str(seat.get("player", "")))


func _on_forget_requested(key: String) -> void:
	_store.forget(key)
	_join_screen.show_seats(_store.seats())


func _on_top_bar_button() -> void:
	if not _playing:
		_show_join_screen("")
	elif _session.state.ended():
		leave()
	elif not _local.running():
		leave("You left the world. It runs on without you: take your seat again on the right.", false)
	elif _session.state.begun():
		leave("You left your world. It runs on without you: go on with it on the left.", false)
	else:
		leave("You left your world. Its clock waits until you come back and start it.", false)


func _on_map_clicked(point: Vector2, button: MouseButton, shift: bool) -> void:
	if not _playing:
		return
	# Typing in the orders panel ends with a click on the map.
	get_viewport().gui_release_focus()
	var on_map := _map.contains(point)
	var place := _map.to_map(point)
	if _orders.picking_withdraw and button in [MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT]:
		if on_map:
			_orders.pick(place)
		return
	match button:
		MOUSE_BUTTON_LEFT:
			_on_unit_picked(_world_overlay.unit_at(_camera.world_to_screen(point)))
		MOUSE_BUTTON_RIGHT:
			if on_map:
				_orders.place(place, shift)


func _select(id: String) -> void:
	_world_overlay.selected = id
	_side_panel.select(id)
	_orders.show_unit(_session.state, _map.frame, _side_panel.selected)


func _on_send_requested(order: Dictionary) -> void:
	_orders.sent(_session.send_order(order))


func _on_preview_requested(order: Dictionary) -> void:
	_orders.asked(_session.ask_preview(order))


func _on_order_answered(reference: int, taken: bool, text: String) -> void:
	var order := _orders.take_answer(reference, taken, text)
	if order == null:
		return
	if not taken:
		_side_panel.note("Your order for %s was refused: %s." % [order.unit, text], Look.ERROR)
		return
	_situation.guide.order_taken()
	if order.action != "instruct":
		# New instructions alone leave the rest as it was.
		_alerts.order_taken(order.unit)
		_show_situation()


func _show_situation() -> void:
	_situation.show_situation(_session.state, _alerts.items)


## Picks a unit in a contact, one that waits for an instruction if there
## is one, and shows the whole contact on the map.
func _on_contact_shown(number: int) -> void:
	var state := _session.state
	var choices := state.awaiting(number)
	if choices.is_empty():
		for own in state.units_in(number):
			if state.commands(str(own.get("id", ""))):
				choices.append(str(own.id))
	if not choices.is_empty() and not choices.has(_side_panel.selected):
		_select(choices[0])
	# The orders panel takes its size in the frame after it opens.
	await get_tree().process_frame
	if _playing:
		_camera.frame_part(_world_overlay.contact_rect(number), CONTACT_PX_PER_M)


func _on_alert_shown(alert: Dictionary) -> void:
	var unit := str(alert.get("unit", ""))
	if unit != "":
		_on_unit_shown(unit)
		return
	var place: Dictionary = alert.get("place", {})
	if not place.is_empty():
		_camera.centre_on(_map.to_world(float(place.get("x", 0)), float(place.get("y", 0))), 0.5)


func _on_alert_dismissed(key: String) -> void:
	_alerts.dismiss(key)
	_show_situation()


## Asks for the player's attention, where the window has not got it: the
## taskbar or dock flashes.
func _ask_attention() -> void:
	if not get_window().has_focus():
		DisplayServer.window_request_attention()


## The player picked a unit, or none with an empty id: it shows, clear of
## the orders panel that opens for it.
func _on_unit_picked(id: String) -> void:
	_select(id)
	if id == "":
		return
	# The panel takes its size in the frame after it opens.
	await get_tree().process_frame
	if _playing and _side_panel.selected == id:
		_camera.bring_clear(_unit_point(id))


func _on_unit_shown(id: String) -> void:
	_select(id)
	_camera.centre_on(_unit_point(id), 0.5)


func _unit_point(id: String) -> Vector2:
	var state := _session.state
	return _world_overlay.point_of(state.unit(id), state.now(Time.get_ticks_msec()))


## Why this client cannot show a world on its map, or empty when it can.
func _map_mismatch(state: WorldState) -> String:
	var world_map := str(state.world.get("map", ""))
	if world_map != _map.map_name:
		return "This world is on the %s map, and this client has only the %s map." % [world_map, _map.map_name]
	var frame: Dictionary = state.world.get("frame", {})
	for key: String in ["west_m", "south_m", "width_m", "height_m"]:
		if int(frame.get(key, -1)) != int(_map.frame.get(key, -2)):
			return (
				"This world's %s map lies elsewhere on the grid than the client's: write the client's map again with `olive-drab client-map`."
				% world_map
			)
	return ""


func _on_screen_resized() -> void:
	_fit_view()
	_on_orders_moved()


## The orders panel came, went or changed its size: what stands beside it
## moves over.
func _on_orders_moved() -> void:
	_fit_situation()
	_on_panels_moved()


## A panel on the map came, went or changed its size: the map can be moved
## out from under it.
func _on_panels_moved() -> void:
	var over: Array[Rect2] = []
	for panel: Control in [_orders, _situation, _summary]:
		if panel.visible and panel.size.x > 0.0 and panel.size.y > 0.0:
			over.append(panel.get_global_rect())
	_camera.covered = over


## Gives the contacts and alerts the strip of the map left of the orders
## panel, or the part above it where that strip is too narrow, and keeps
## them off the scale bar.
func _fit_situation() -> void:
	var room := _room_on_map()
	if _orders.visible:
		var strip := _orders.position.x - GAP - room.position.x
		if strip >= SituationList.LEAST_WIDTH:
			room.size.x = strip
		else:
			room.size.y = minf(room.size.y, _orders.position.y - GAP - room.position.y)
	_situation.fit(room)


## The part of the screen for what stands on the map: all of the map's own,
## but for a gap round it and the scale bar at its foot.
func _room_on_map() -> Rect2:
	var view := _camera.visible_rect()
	return Rect2(view.position + Vector2(GAP, GAP), Vector2(view.size.x - 2.0 * GAP, view.size.y - GAP - MapOverlay.SCALE_PX))


## Keeps the map's middle in the part of the screen the panels leave.
func _fit_view() -> void:
	var screen := get_viewport().get_visible_rect().size
	var top := TopBar.HEIGHT if _top_bar.visible else 0.0
	var right := SidePanel.WIDTH if _side_panel.visible else 0.0
	_camera.view_rect = Rect2(0.0, top, screen.x - right, screen.y - top)
	var above := _overlay.corner_height() + 6.0
	_orders.fit(above, screen.y - top - above - MAP_ABOVE_ORDERS)
	_fit_situation()
	_summary.fit(_room_on_map())


func _on_view_changed() -> void:
	_view.show_scale(_camera.px_per_m())


## Says what went wrong in the middle of the screen, and on the console.
func _show_message(text: String) -> void:
	printerr(text)
	_message.text = text
	_message.visible = true
