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

const WIDTH := 380.0
## The most alerts on show at once; the rest wait their turn.
const MOST := 4
## Which kinds of alert come first.
const FIRST := {"contact": 0, "returned": 1, "objective": 2}

## The alerts on show, in their order, for checks.
var showing: Array[Dictionary] = []


func _ready() -> void:
	anchor_left = 0.0
	anchor_right = 0.0
	anchor_top = 0.0
	anchor_bottom = 0.0
	offset_left = 10.0
	offset_top = TopBar.HEIGHT + 10.0
	custom_minimum_size.x = WIDTH
	# Clicks between the alerts reach the map.
	mouse_filter = MOUSE_FILTER_IGNORE
	add_theme_constant_override("separation", 6)


## Shows the alerts, given oldest first.
func show_alerts(alerts: Array[Dictionary]) -> void:
	for child in get_children():
		remove_child(child)
		child.queue_free()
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
		add_child(_row(alerts[i]))
	if alerts.size() > MOST:
		var more := PanelContainer.new()
		more.add_theme_stylebox_override("panel", Look.panel(6.0))
		more.add_child(Look.label("and %d more: put some away to see them" % (alerts.size() - MOST), 13, Look.DIM))
		add_child(more)
	size = Vector2(WIDTH, 0.0)


func _row(alert: Dictionary) -> PanelContainer:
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
	words.add_theme_constant_override("separation", 2)
	row.add_child(words)
	words.add_child(Look.label(Alerts.title(alert), 14, colour))
	var said := Look.label(Alerts.text(alert), 13)
	said.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	words.add_child(said)
	var show_it := Button.new()
	show_it.text = "Show"
	show_it.focus_mode = FOCUS_NONE
	show_it.size_flags_vertical = SIZE_SHRINK_CENTER
	show_it.tooltip_text = "Pick the unit and show it on the map." if alert.has("unit") else "Show it on the map."
	show_it.pressed.connect(func() -> void: shown.emit(alert))
	row.add_child(show_it)
	var away := Button.new()
	away.text = "×"
	away.focus_mode = FOCUS_NONE
	away.size_flags_vertical = SIZE_SHRINK_CENTER
	away.tooltip_text = "Put this alert away."
	away.pressed.connect(func() -> void: dismissed.emit(str(alert.get("key", ""))))
	row.add_child(away)
	return panel
