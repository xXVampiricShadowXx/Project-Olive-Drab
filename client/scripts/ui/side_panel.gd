# SPDX-License-Identifier: AGPL-3.0-or-later
## The panel down the right of the screen: the side's own units, what the
## picked one is doing, and the side's log as it comes.
class_name SidePanel
extends PanelContainer

## The player picked a unit in the list.
signal unit_picked(id: String)
## The player asked to see a unit close up: they double-clicked it.
signal unit_shown(id: String)

const WIDTH := 380.0
## The most log entries on show; older ones make room for new.
const LOG_LINES := 1000
## How often the picked unit's lines are written again while it moves,
## in seconds.
const DETAILS_EVERY := 0.25

var state: WorldState
var map: MapData
## The id of the picked unit, or empty.
var selected := ""
var _units: ItemList
var _details: Label
var _log: RichTextLabel
var _log_lines := 0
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
	add_theme_stylebox_override("panel", Look.panel())
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 6)
	add_child(column)
	column.add_child(Look.heading("Your units"))
	_units = ItemList.new()
	_units.custom_minimum_size.y = 240.0
	_units.focus_mode = FOCUS_NONE
	_units.add_theme_font_size_override("font_size", 14)
	_units.item_selected.connect(_on_item_selected)
	_units.item_activated.connect(_on_item_activated)
	column.add_child(_units)
	_details = Look.label("", 14)
	_details.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_details.custom_minimum_size.y = 128.0
	column.add_child(_details)
	column.add_child(Look.heading("Log"))
	_log = RichTextLabel.new()
	_log.size_flags_vertical = SIZE_EXPAND_FILL
	_log.scroll_following = true
	_log.selection_enabled = true
	_log.add_theme_font_size_override("normal_font_size", 13)
	_log.add_theme_color_override("default_color", Look.TEXT)
	column.add_child(_log)


## Shows a world's units and log.
func show_world(world_state: WorldState, map_data: MapData) -> void:
	state = world_state
	map = map_data
	selected = ""
	_ids.clear()
	_units.clear()
	for own: Dictionary in state.units:
		_add_unit(str(own.get("id", "")))
	_log.clear()
	_log_lines = 0
	_add_entries(state.entries)
	_show_details()


## Takes in what changed: [method WorldState.take_update]'s answer, or
## `all` after a new snapshot.
func take_changes(changed: Dictionary) -> void:
	if state == null:
		return
	if changed.get("all", false):
		var keep := selected
		show_world(state, map)
		select(keep)
		return
	for id: String in changed.get("units", []):
		var row := _ids.find(id)
		if row < 0:
			_add_unit(id)
		else:
			_show_unit(row)
	_add_entries(changed.get("entries", []))
	_show_details()


## Picks a unit, or none with an empty id.
func select(id: String) -> void:
	selected = id
	var row := _ids.find(id)
	if row < 0:
		selected = ""
		_units.deselect_all()
	else:
		_units.select(row)
		_units.ensure_current_is_visible()
	_show_details()


## Adds a line of the client's own to the foot of the log, at the
## world's time now, such as an order the server refused. It is not part
## of the side's log, and goes when the log is shown again.
func note(text: String, colour := Look.TEXT) -> void:
	if state == null:
		return
	if _log_lines > 0:
		_log.newline()
	_log.push_color(Look.DIM)
	_log.add_text("%s  " % WorldState.time_text(state.now(Time.get_ticks_msec()), true))
	_log.pop()
	_log.push_color(colour)
	_log.add_text(text)
	_log.pop()
	_log_lines += 1


## The log as it is shown, for checks.
func log_text() -> String:
	return _log.get_parsed_text()


## How many units the list shows, for checks.
func unit_count() -> int:
	return _units.item_count


func _process(delta: float) -> void:
	if selected == "":
		return
	_since_details += delta
	if _since_details >= DETAILS_EVERY:
		_show_details()


func _add_unit(id: String) -> void:
	_ids.append(id)
	_units.add_item("")
	_show_unit(_ids.size() - 1)


## A unit's row: its id and name, and what it is doing.
func _show_unit(row: int) -> void:
	var own := state.unit(_ids[row])
	var doing := str(own.get("posture", ""))
	var colour := Look.TEXT
	match str(own.get("status", "")):
		"coming":
			doing = "comes at %s" % WorldState.time_text(float(own.get("arrives", 0))).get_slice(" ", 1)
			colour = Look.DIM
		"left":
			doing = "left the map"
			colour = Look.DIM
	if own.has("contact"):
		doing = "in contact, %s" % doing
		colour = Look.CONTACT
	_units.set_item_text(row, "%s  %s: %s" % [own.get("id", ""), own.get("name", ""), doing])
	_units.set_item_custom_fg_color(row, colour)
	var tip := "\n".join(Describe.unit(state, map.frame, own, state.now(Time.get_ticks_msec())))
	if not state.commands(_ids[row]):
		tip += "\nAnother seat of your side commands it."
		_units.set_item_custom_fg_color(row, Look.DIM)
	_units.set_item_tooltip(row, tip)


func _show_details() -> void:
	_since_details = 0.0
	if state == null:
		_details.text = ""
		return
	if selected == "":
		_details.text = "Pick a unit in the list or on the map to see what it is doing."
		return
	var own := state.unit(selected)
	var lines := Describe.unit(state, map.frame, own, state.now(Time.get_ticks_msec()))
	if not state.commands(selected):
		lines.append("Another seat of your side commands it.")
	_details.text = "\n".join(lines)


## Adds log entries at the foot of the log, each with its time.
func _add_entries(entries: Array) -> void:
	for entry: Dictionary in entries:
		if _log_lines > 0:
			_log.newline()
		var colour := Look.TEXT
		var event: Dictionary = entry.get("event", {})
		if str(event.get("type", "")) == "contact_report":
			colour = Look.CONTACT
		elif str(entry.get("to", "")) == "public":
			colour = Look.PUBLIC
		_log.push_color(Look.DIM)
		_log.add_text("%s  " % entry.get("time", ""))
		_log.pop()
		_log.push_color(colour)
		_log.add_text(str(entry.get("text", "")))
		_log.pop()
		_log_lines += 1
	while _log_lines > LOG_LINES:
		_log.remove_paragraph(0)
		_log_lines -= 1


func _on_item_selected(row: int) -> void:
	select(_ids[row])
	unit_picked.emit(selected)


func _on_item_activated(row: int) -> void:
	select(_ids[row])
	unit_shown.emit(selected)
