# SPDX-License-Identifier: AGPL-3.0-or-later
## The bar across the top of the screen. In a world: the world and the
## seat, the world's clock, running on between the server's updates, how
## fast it runs when that is not real time, the light and the weather,
## how the connection stands, and buttons to open the guide and to leave.
## In a world of the player's own that has not begun, a button starts its
## clock. In one that has ended, a button opens its summary in the guide's
## place. With the map alone: the map's name, and a button to go back.
## Either way, the display's menu.
class_name TopBar
extends PanelContainer

## The player pressed the bar's button: Leave in a world, Back with the
## map alone.
signal button_pressed
## The player starts the clock of their own world.
signal begin_pressed
## The player opens the guide, or closes it.
signal guide_pressed
## The player opens the summary of a world that has ended, or closes it.
signal summary_pressed
signal feedback_pressed

const HEIGHT := 48.0

var state: WorldState
## The display's menu, for the main screen to give its settings.
var display: DisplayMenu
## Whether the player is the world's host, who starts its clock.
var _hosts := false
var _title: Label
var _clock: Label
var _begin: Button
var _light: Label
var _weather: Label
var _status: Label
var _guide: Button
var _summary: Button
var _feedback: Button
var _button: Button


func _ready() -> void:
	anchor_left = 0.0
	anchor_right = 1.0
	anchor_top = 0.0
	anchor_bottom = 0.0
	offset_left = 0.0
	offset_right = 0.0
	offset_top = 0.0
	offset_bottom = HEIGHT
	theme = Look.theme()
	add_theme_stylebox_override("panel", Look.panel(8.0))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	add_child(row)
	_title = _part(row, Look.BODY, Look.TEXT, 3.0)
	_clock = _part(row, 22, Look.TEXT)
	_begin = Look.button("Start the clock", "From then on the world runs in real time, and nothing stops it.")
	Look.make_main(_begin)
	_begin.pressed.connect(_on_begin)
	row.add_child(_begin)
	_light = _part(row, Look.BODY, Look.TEXT)
	_weather = _part(row, Look.BODY, Look.TEXT)
	_status = _part(row, Look.SMALL, Look.DIM, 2.0)
	_status.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	var buttons := HBoxContainer.new()
	buttons.add_theme_constant_override("separation", 6)
	row.add_child(buttons)
	_guide = Look.button("Guide", "Your side's mission, and how to give a first order.")
	_guide.pressed.connect(guide_pressed.emit)
	buttons.add_child(_guide)
	_summary = Look.button("Summary", "How the world went for your side.")
	_summary.pressed.connect(summary_pressed.emit)
	buttons.add_child(_summary)
	_feedback = Look.button("Feedback", "Report a problem or share an idea. F8 marks a moment for later, keeping the last three.")
	_feedback.pressed.connect(feedback_pressed.emit)
	buttons.add_child(_feedback)
	display = DisplayMenu.new()
	buttons.add_child(display)
	_button = Look.button("")
	_button.pressed.connect(button_pressed.emit)
	buttons.add_child(_button)
	show_map_only("")


## Shows a world, and the seat in it. Its `hosts` is whether the player is
## the one to start its clock.
func show_world(world_state: WorldState, world_name: String, hosts := false) -> void:
	state = world_state
	_hosts = hosts
	var side_name := str(state.side.get("name", MapStyle.side_name(state.side_id())))
	_title.text = "%s: %s, %s" % [world_name, state.seat.get("name", ""), side_name]
	_title.tooltip_text = _title.text
	_feedback.show()
	_begin.disabled = false
	_button.text = "Leave"
	refresh()


## Shows the map alone.
func show_map_only(map_name: String) -> void:
	state = null
	_title.text = map_name
	_title.tooltip_text = ""
	for label in [_clock, _light, _weather, _status]:
		(label as Label).text = ""
	_begin.hide()
	_guide.hide()
	_summary.hide()
	_feedback.hide()
	_button.text = "Back"


func show_marks(count: int) -> void:
	_feedback.text = "Feedback" if count == 0 else "Feedback (%d)" % count


## Says how the connection stands.
func show_status(text: String) -> void:
	_status.text = text
	_status.tooltip_text = text


## Shows the light and the weather again, after an update, and the buttons
## that the world calls for: the guide is about giving orders, which a world
## that has ended takes no more.
func refresh() -> void:
	if state == null:
		return
	_light.text = Describe.light(state)
	_weather.text = Describe.weather(state)
	_guide.visible = not state.ended()
	_summary.visible = not state.summary.is_empty()
	_process(0.0)


## What the clock says, for checks.
func clock_text() -> String:
	return _clock.text


func _process(_delta: float) -> void:
	if state == null or not state.has_world():
		return
	var at_ms := Time.get_ticks_msec()
	var now := state.now(at_ms)
	var text := WorldState.time_text(now, true)
	var speed := float(state.world.get("speed", 1))
	_begin.visible = _hosts and not state.begun()
	if state.ended() or now >= float(state.world.get("end", INF)):
		text = "Ended at %s" % WorldState.time_text(now)
	elif not state.begun():
		text = WorldState.time_text(now)
		if state.begins_in(at_ms) >= 0.0:
			text += ", begins in %s" % WorldState.span_text(state.begins_in(at_ms))
		elif not _hosts:
			text += ", waits for its host to begin"
	elif speed != 1.0:
		text += "  ×%d" % int(speed)
	if _clock.text != text:
		_clock.text = text


## Once is enough: the button waits for the clock to start.
func _on_begin() -> void:
	_begin.disabled = true
	begin_pressed.emit()


## A label in the bar. One with a share of the room left over takes that
## share, and cuts its text short to fit.
func _part(row: HBoxContainer, font_size: int, colour: Color, share := 0.0) -> Label:
	var label := Look.label("", font_size, colour)
	label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	if share > 0.0:
		label.size_flags_horizontal = SIZE_EXPAND_FILL
		label.size_flags_stretch_ratio = share
		label.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		label.mouse_filter = MOUSE_FILTER_PASS
	row.add_child(label)
	return label
