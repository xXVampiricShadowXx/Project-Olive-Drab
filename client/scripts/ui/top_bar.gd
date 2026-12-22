# SPDX-License-Identifier: AGPL-3.0-or-later
## The bar across the top of the screen. In a world: the world and the
## seat, the world's clock, running on between the server's updates, how
## fast it runs when that is not real time, the light and the weather,
## how the connection stands, and a button to leave. With the map alone:
## the map's name, and a button to join a world. Either way, the
## display's menu.
class_name TopBar
extends PanelContainer

## The player pressed the bar's button: Leave in a world, Join a world
## with the map alone.
signal button_pressed

const HEIGHT := 48.0

var state: WorldState
## The display's menu, for the main screen to give its settings.
var display: DisplayMenu
var _title: Label
var _clock: Label
var _light: Label
var _weather: Label
var _status: Label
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
	row.add_theme_constant_override("separation", 20)
	add_child(row)
	_title = _part(row, Look.BODY, Look.TEXT, 3.0)
	_clock = _part(row, 22, Look.TEXT)
	_light = _part(row, Look.BODY, Look.TEXT)
	_weather = _part(row, Look.BODY, Look.TEXT)
	_status = _part(row, Look.SMALL, Look.DIM, 2.0)
	_status.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	var buttons := HBoxContainer.new()
	buttons.add_theme_constant_override("separation", 6)
	row.add_child(buttons)
	display = DisplayMenu.new()
	buttons.add_child(display)
	_button = Look.button("")
	_button.pressed.connect(button_pressed.emit)
	buttons.add_child(_button)
	show_map_only("")


## Shows a world, and the seat in it.
func show_world(world_state: WorldState, world_name: String) -> void:
	state = world_state
	var side_name := str(state.side.get("name", MapStyle.side_name(state.side_id())))
	_title.text = "%s: %s, %s" % [world_name, state.seat.get("name", ""), side_name]
	_title.tooltip_text = _title.text
	_button.text = "Leave"
	refresh()


## Shows the map alone.
func show_map_only(map_name: String) -> void:
	state = null
	_title.text = map_name
	_title.tooltip_text = ""
	for label in [_clock, _light, _weather, _status]:
		(label as Label).text = ""
	_button.text = "Join a world"


## Says how the connection stands.
func show_status(text: String) -> void:
	_status.text = text
	_status.tooltip_text = text


## Shows the light and the weather again, after an update.
func refresh() -> void:
	if state == null:
		return
	_light.text = Describe.light(state)
	_weather.text = Describe.weather(state)
	_process(0.0)


func _process(_delta: float) -> void:
	if state == null or not state.has_world():
		return
	var now := state.now(Time.get_ticks_msec())
	var text := WorldState.time_text(now, true)
	var speed := float(state.world.get("speed", 1))
	if state.clock.get("ended", false) or now >= float(state.world.get("end", INF)):
		text = "Ended at %s" % WorldState.time_text(now)
	elif speed != 1.0:
		text += "  ×%d" % int(speed)
	if _clock.text != text:
		_clock.text = text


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
