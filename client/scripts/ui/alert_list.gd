# SPDX-License-Identifier: AGPL-3.0-or-later
## The alerts down the top left of the map: what the player should not
## miss. Contacts that wait on the player come first, then orders that
## came back, then objectives, each the newest first. Each has a button to
## show what it is about, and one to put it away.
class_name AlertList
extends VBoxContainer

## The player asked to see what an alert is about.
signal shown(alert: Dictionary)
## The player put an alert away.
signal dismissed(key: String)

const WIDTH := 370.0
## The most alerts on show at once; the rest wait their turn.
const MOST := 4
## Which kinds of alert come first.
const FIRST := {"contact": 0, "returned": 1, "objective": 2}
## How often the alerts' words are written again, in seconds, since the
## time left to answer a contact runs down.
const WORDS_EVERY := 0.25

## The alerts on show, in their order, for checks.
var showing: Array[Dictionary] = []

var _state: WorldState
## What each alert on show says, in the same order.
var _words: Array[Label] = []
## Which alerts the rows are for, by their keys and headings. The rows
## are made again only when these change, so that a button is not taken
## from under the pointer because a line of text changed.
var _rows_for: Array = []
var _since_words := 0.0


func _ready() -> void:
	anchor_left = 0.0
	anchor_right = 0.0
	anchor_top = 0.0
	anchor_bottom = 0.0
	offset_left = 10.0
	offset_top = TopBar.HEIGHT + 10.0
	custom_minimum_size.x = WIDTH
	theme = Look.theme()
	# Clicks between the alerts reach the map.
	mouse_filter = MOUSE_FILTER_IGNORE
	add_theme_constant_override("separation", 6)


## Shows a world's alerts, given oldest first.
func show_alerts(state: WorldState, alerts: Array[Dictionary]) -> void:
	_state = state
	showing.clear()
	var order: Array[int] = []
	for i in alerts.size():
		order.append(i)
	order.sort_custom(
		func(a: int, b: int) -> bool:
			var first_a: int = FIRST.get(alerts[a].get("kind", ""), FIRST.size())
			var first_b: int = FIRST.get(alerts[b].get("kind", ""), FIRST.size())
			return first_a < first_b if first_a != first_b else a > b
	)
	for i in order.slice(0, MOST):
		showing.append(alerts[i])
	var rows_for: Array = showing.map(func(alert: Dictionary) -> Array: return [alert.key, Alerts.title(alert), alert.get("lost", false)])
	rows_for.append(alerts.size() - showing.size())
	if rows_for != _rows_for:
		_rows_for = rows_for
		_make_rows(alerts.size() - showing.size())
	_write_words()


func _process(delta: float) -> void:
	_since_words += delta
	if _since_words >= WORDS_EVERY:
		_write_words()


## Writes what each alert says now.
func _write_words() -> void:
	_since_words = 0.0
	if _state == null:
		return
	var now := _state.now(Time.get_ticks_msec())
	for i in _words.size():
		var words := Alerts.text(showing[i], _state, now)
		if _words[i].text != words:
			_words[i].text = words


func _make_rows(more: int) -> void:
	for child in get_children():
		remove_child(child)
		child.queue_free()
	_words.clear()
	for alert in showing:
		add_child(_row(alert))
	if more > 0:
		var box := PanelContainer.new()
		box.add_theme_stylebox_override("panel", Look.panel(6.0))
		box.add_child(Look.label("and %d more: put some away to see them" % more, Look.SMALL, Look.DIM))
		add_child(box)
	size = Vector2(WIDTH, 0.0)


func _row(alert: Dictionary) -> PanelContainer:
	var key := str(alert.key)
	var colour := Look.HEADING
	match str(alert.get("kind", "")):
		"contact":
			colour = Look.CONTACT
		"returned":
			colour = Look.ERROR
		"objective":
			if alert.get("lost", false):
				colour = Look.ERROR
	var box := Look.panel(8.0)
	box.border_width_left = 4
	box.border_color = colour
	var panel := PanelContainer.new()
	panel.add_theme_stylebox_override("panel", box)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	panel.add_child(row)
	var words := VBoxContainer.new()
	words.size_flags_horizontal = SIZE_EXPAND_FILL
	words.add_theme_constant_override("separation", 1)
	row.add_child(words)
	words.add_child(Look.label(Alerts.title(alert), Look.BODY, colour))
	var said := Look.paragraph("", Look.BODY - 1)
	words.add_child(said)
	_words.append(said)
	var show_it := Look.button("Show", "Pick the unit and show it on the map." if alert.has("unit") else "Show it on the map.")
	show_it.size_flags_vertical = SIZE_SHRINK_CENTER
	show_it.pressed.connect(func() -> void: _show(key))
	row.add_child(show_it)
	var away := Look.button("×", "Put this alert away.")
	away.size_flags_vertical = SIZE_SHRINK_CENTER
	away.pressed.connect(func() -> void: dismissed.emit(key))
	row.add_child(away)
	return panel


## Asks to show what an alert is about, as the alert stands now.
func _show(key: String) -> void:
	for alert in showing:
		if alert.key == key:
			shown.emit(alert)
			return
