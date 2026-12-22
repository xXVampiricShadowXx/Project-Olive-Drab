# SPDX-License-Identifier: AGPL-3.0-or-later
## An alert ([Alerts]) in the list down the left of the map: what it
## says, a button to show what it is about, and one to put it away.
class_name AlertRow
extends PanelContainer

## The player asked to see what the alert is about.
signal shown(alert: Dictionary)
## The player put the alert away.
signal dismissed(key: String)

var alert := {}
var _edge: StyleBoxFlat
var _title: Label
var _words: Label
var _show: Button


func _ready() -> void:
	_edge = Look.card(Look.HEADING)
	add_theme_stylebox_override("panel", _edge)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	add_child(row)
	var words := VBoxContainer.new()
	words.size_flags_horizontal = SIZE_EXPAND_FILL
	words.add_theme_constant_override("separation", 1)
	row.add_child(words)
	_title = Look.paragraph()
	words.add_child(_title)
	_words = Look.paragraph("", Look.BODY - 1)
	words.add_child(_words)
	_show = Look.button("Show")
	_show.size_flags_vertical = SIZE_SHRINK_CENTER
	_show.pressed.connect(func() -> void: shown.emit(alert))
	row.add_child(_show)
	var away := Look.button("×", "Put this alert away.")
	away.size_flags_vertical = SIZE_SHRINK_CENTER
	away.pressed.connect(func() -> void: dismissed.emit(str(alert.key)))
	row.add_child(away)


## Shows an alert, and what it says at the world's time `t`.
func write(state: WorldState, now_alert: Dictionary, t: float) -> void:
	alert = now_alert
	var colour := Look.HEADING
	if alert.get("kind", "") == "returned" or alert.get("lost", false):
		colour = Look.ERROR
	elif alert.get("kind", "") == "stopped":
		colour = Look.CONTACT
	_edge.border_color = colour
	_title.add_theme_color_override("font_color", colour)
	_title.text = Alerts.title(alert)
	_words.text = Look.unbroken(Alerts.text(alert, state, t))
	_show.tooltip_text = "Pick the unit and show it on the map." if alert.has("unit") else "Show it on the map."
