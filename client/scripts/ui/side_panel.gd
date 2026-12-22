# SPDX-License-Identifier: AGPL-3.0-or-later
## The panel down the right of the screen: the side's own units, how the
## picked one stands ([UnitCard]), and the side's log as it comes, all of
## it or the part the player picks ([LogFilter]). The log reads in plain
## words, or as the engine keeps it once the player asks for its details.
class_name SidePanel
extends PanelContainer

## The player picked a unit in the list.
signal unit_picked(id: String)
## The player asked to see a unit close up: they double-clicked it.
signal unit_shown(id: String)

const WIDTH := 400.0
## The list grows with the units in it, up to this many, or as many as a
## small screen leaves room for; more than that scroll.
const LONGEST_LIST := 11
const SHORTEST_LIST := 4
## The height of a row in the list, and of everything in the panel but the
## list, with some of the log.
const ROW_PX := 27.0
const REST_PX := 540.0
## The most log entries on show; older ones make room for new.
const LOG_LINES := 1000
## How often the picked unit's lines are written again, in seconds: it
## moves, and the time it has left runs down.
const DETAILS_EVERY := 0.25

var state: WorldState
var map: MapData
## The id of the picked unit, or empty.
var selected := ""
## The id of the unit whose row is under the pointer, or empty.
var pointed := ""
var _units: ItemList
var _card: UnitCard
var _log: RichTextLabel
var _log_details: Button
var _filters := {}
var _filter := LogFilter.new()
## The log's entries, and the client's own lines among them, in order.
var _lines: Array[Dictionary] = []
## How many lines the log shows, and the day the last of them fell on.
var _shown := 0
var _last_day := -1
## The unit ids, in the list's order.
var _ids: Array[String] = []
var _since_details := 0.0


func _ready() -> void:
	anchor_left = 1.0
	anchor_right = 1.0
	anchor_top = 0.0
	anchor_bottom = 1.0
	offset_left = -WIDTH
	offset_right = 0.0
	offset_top = TopBar.HEIGHT
	offset_bottom = 0.0
	theme = Look.theme()
	add_theme_stylebox_override("panel", Look.panel())
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 6)
	add_child(column)
	column.add_child(Look.heading("Your units"))
	_units = ItemList.new()
	_units.auto_height = true
	_units.focus_mode = FOCUS_NONE
	_units.item_selected.connect(_on_item_selected)
	_units.item_activated.connect(_on_item_activated)
	_units.mouse_exited.connect(func() -> void: pointed = "")
	_units.gui_input.connect(_on_units_input)
	column.add_child(_units)
	_card = UnitCard.new()
	column.add_child(_card)
	var over := HBoxContainer.new()
	column.add_child(over)
	var heading := Look.heading("Log")
	heading.size_flags_horizontal = SIZE_EXPAND_FILL
	over.add_child(heading)
	_log_details = Look.button("Details", "Show each entry as the engine keeps it, with the dice, the orders' names and every step of an exchange.")
	_log_details.toggle_mode = true
	Look.make_small(_log_details)
	_log_details.toggled.connect(func(_on: bool) -> void: show_log(_filter.choice))
	over.add_child(_log_details)
	var choices := HFlowContainer.new()
	choices.add_theme_constant_override("h_separation", 3)
	choices.add_theme_constant_override("v_separation", 3)
	column.add_child(choices)
	var group := ButtonGroup.new()
	group.allow_unpress = false
	for choice: String in LogFilter.NAMES:
		var button := Look.button(LogFilter.NAMES[choice], LogFilter.TIPS[choice])
		button.toggle_mode = true
		button.button_group = group
		button.button_pressed = choice == LogFilter.ALL
		Look.make_small(button)
		button.pressed.connect(show_log.bind(choice))
		choices.add_child(button)
		_filters[choice] = button
	_log = RichTextLabel.new()
	_log.size_flags_vertical = SIZE_EXPAND_FILL
	_log.scroll_following = true
	_log.selection_enabled = true
	_log.add_theme_constant_override("paragraph_separation", 4)
	_log.add_theme_font_size_override("normal_font_size", Look.BODY - 1)
	_log.add_theme_color_override("default_color", Look.TEXT)
	column.add_child(_log)
	resized.connect(_fit_list)


## Shows a world's units and log.
func show_world(world_state: WorldState, map_data: MapData) -> void:
	state = world_state
	map = map_data
	selected = ""
	pointed = ""
	_list_units()
	_lines.clear()
	for entry: Dictionary in state.entries:
		_lines.append(entry)
	show_log(LogFilter.ALL)
	select("")


## Takes in what changed: [method WorldState.take_update]'s answer, or
## `all` after a new snapshot.
func take_changes(changed: Dictionary) -> void:
	if state == null:
		return
	if changed.get("all", false) or changed.get("ended", false):
		_list_units()
		select(selected)
	for id: String in changed.get("units", []):
		var row := _ids.find(id)
		if row < 0:
			_add_unit(id)
		else:
			_show_unit(row)
	for entry: Dictionary in changed.get("entries", []):
		_lines.append(entry)
		_add_line(entry)
	_show_details()


## Picks a unit, or none with an empty id.
func select(id: String) -> void:
	var before := selected
	selected = id
	var row := _ids.find(id)
	if row < 0:
		selected = ""
		_units.deselect_all()
	else:
		_units.select(row)
		_units.ensure_current_is_visible()
	(_filters[LogFilter.UNIT] as Button).text = selected if selected != "" else LogFilter.NAMES[LogFilter.UNIT]
	if selected != before and _filter.choice == LogFilter.UNIT:
		show_log(LogFilter.UNIT)
	_show_details()


## Shows the log's entries of one of [LogFilter]'s choices.
func show_log(choice: String) -> void:
	_filter = LogFilter.new(choice, selected)
	(_filters[choice] as Button).button_pressed = true
	_log.clear()
	_shown = 0
	_last_day = -1
	if choice == LogFilter.UNIT and selected == "":
		_log.push_color(Look.DIM)
		_log.add_text("Pick a unit to read what the log says of it.")
		_log.pop()
		return
	for line in _lines:
		_add_line(line)


## Adds a line of the client's own to the foot of the log, at the
## world's time now, such as an order the server refused. It is not part
## of the side's log, and goes when the player leaves the world.
func note(text: String, colour := Look.TEXT) -> void:
	if state == null:
		return
	var line := {"at": state.now(Time.get_ticks_msec()), "text": text, "note": colour}
	_lines.append(line)
	_add_line(line)


## What the picked unit's card says, for checks.
func card_text() -> String:
	return _card.full_text()


## The log as it is shown, for checks.
func log_text() -> String:
	return _log.get_parsed_text()


## How many units the list shows, for checks.
func unit_count() -> int:
	return _units.item_count


func _process(delta: float) -> void:
	if not visible:
		pointed = ""
	if state == null:
		return
	_since_details += delta
	if _since_details >= DETAILS_EVERY:
		_show_details()


func _list_units() -> void:
	_ids.clear()
	_units.clear()
	for own: Dictionary in state.units:
		_add_unit(str(own.get("id", "")))


func _add_unit(id: String) -> void:
	_ids.append(id)
	_units.add_item("")
	# The map says what the unit under the pointer is doing, as it does
	# for one on the map, and keeps it up to date.
	_units.set_item_tooltip_enabled(_ids.size() - 1, false)
	_show_unit(_ids.size() - 1)
	_fit_list()


## Gives the list room for its units, as far as the screen has it.
func _fit_list() -> void:
	var room := floori((size.y - REST_PX) / ROW_PX)
	var rows := clampi(room, SHORTEST_LIST, LONGEST_LIST)
	_units.auto_height = _ids.size() <= rows
	_units.custom_minimum_size.y = 0.0 if _units.auto_height else ROW_PX * rows


## A unit's row: its id and name, and what it is doing.
func _show_unit(row: int) -> void:
	var own := state.unit(_ids[row])
	var doing := str(own.get("posture", ""))
	var colour := Look.TEXT
	match str(own.get("status", "")):
		"coming":
			doing = "never came" if state.ended() else "comes at %s" % WorldState.time_text(float(own.get("arrives", 0))).get_slice(" ", 1)
			colour = Look.DIM
		"left":
			doing = "left the map"
			colour = Look.DIM
	if own.has("contact"):
		doing = "in contact, %s" % doing
		colour = Look.CONTACT
	elif Describe.waits_for_orders(own) and not state.ended():
		doing += ", waits for orders"
		colour = Look.CONTACT
	if not state.commands(_ids[row]):
		colour = Look.DIM
	_units.set_item_text(row, "%s  %s: %s" % [own.get("id", ""), own.get("name", ""), doing])
	_units.set_item_custom_fg_color(row, colour)


func _show_details() -> void:
	_since_details = 0.0
	if state == null or selected == "":
		_card.show_none(state != null and state.ended())
	else:
		_card.show_unit(state, map.frame, state.unit(selected), state.now(Time.get_ticks_msec()))


## What the log says of an entry: its plain words, which are empty when
## another entry tells it, or its own text, for the player who asks for the
## details, and from an older server.
func _said(line: Dictionary) -> String:
	if _log_details.button_pressed or not line.has("plain"):
		return str(line.get("text", ""))
	return str(line.plain)


## Adds a line at the foot of the log with its time, if the log shows
## its kind, under a heading for its day when that is a new one.
func _add_line(line: Dictionary) -> void:
	var own_line := line.has("note")
	var said := _said(line)
	# The filter goes by every entry, those that say nothing included.
	if (not own_line and not _filter.takes(line)) or said == "":
		return
	var at := float(line.get("at", 0))
	var day := floori(at / 86400.0)
	if day != _last_day:
		_last_day = day
		_start_line()
		_log.push_color(Look.HEADING)
		_log.add_text("Day %d" % (day + 1))
		_log.pop()
	_start_line()
	_log.push_color(Look.DIM)
	_log.add_text("%s  " % WorldState.time_text(at, true).get_slice(" ", 1))
	_log.pop()
	_log.push_color(_colour_of(line))
	_log.add_text(said)
	_log.pop()
	while _shown > LOG_LINES:
		_log.remove_paragraph(0)
		_shown -= 1


## A line's colour: the client's own have theirs, and a contact report and
## what both sides read stand out. Both read an exchange's dice, but not
## its plain words, which tell what the side's own units did.
func _colour_of(line: Dictionary) -> Color:
	if line.has("note"):
		return line.note
	var event := str((line.get("event", {}) as Dictionary).get("type", ""))
	if event == "contact_report":
		return Look.CONTACT
	var own_words := event == "exchange_rolled" and line.has("plain") and not _log_details.button_pressed
	return Look.PUBLIC if str(line.get("to", "")) == "public" and not own_words else Look.TEXT


func _start_line() -> void:
	if _shown > 0:
		_log.newline()
	_shown += 1


func _on_units_input(event: InputEvent) -> void:
	if event is InputEventMouseMotion:
		var row := _units.get_item_at_position((event as InputEventMouseMotion).position, true)
		pointed = _ids[row] if row >= 0 and row < _ids.size() else ""


func _on_item_selected(row: int) -> void:
	select(_ids[row])
	unit_picked.emit(selected)


func _on_item_activated(row: int) -> void:
	select(_ids[row])
	unit_shown.emit(selected)
