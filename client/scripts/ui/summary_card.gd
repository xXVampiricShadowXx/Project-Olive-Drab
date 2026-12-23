# SPDX-License-Identifier: AGPL-3.0-or-later
## How the world went for the player's side, on a card over the map once it
## has ended, as the server sums it up: the result and why, who holds how
## many objectives, what the side kept of its strength, the objectives that
## changed hands, and what each of the side's units went through.
##
## It opens by itself when the world ends, and in a world that had ended
## when the player joined it; after that, from the button at the top.
class_name SummaryCard
extends PanelContainer

signal feedback_pressed

## How wide it is, where the map has room for that.
const WIDTH := 760.0
## The least height of what scrolls in it, however little room there is.
const LEAST_BODY := 120.0
## Room above each heading in it.
const ABOVE_HEADING := 8.0
## The colour of its title, by how the world went for the side.
const COLOURS := {"won": Look.GOOD, "lost": Look.ERROR}
## What stands for nothing at all in a table.
const NONE := "–"
## What strength is counted in, for the player.
const STRENGTH_TIP := "A unit goes down by steps: fresh, pressured, depleted, broken. Each step leaves its side fewer points."

var _title: Label
var _scroll: ScrollContainer
var _inside: MarginContainer
var _body: VBoxContainer
## The part of the screen it may take.
var _room := Rect2()
## What it says, a line for each row, for checks.
var _said := PackedStringArray()


func _init() -> void:
	theme = Look.theme()
	var box := Look.card(Look.HEADING)
	box.set_content_margin_all(14.0)
	add_theme_stylebox_override("panel", box)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 6)
	add_child(column)
	var top := HBoxContainer.new()
	column.add_child(top)
	_title = Look.label("", 26)
	_title.size_flags_horizontal = SIZE_EXPAND_FILL
	top.add_child(_title)
	var feedback := Look.button("Share playtest", "Send your result or tell the team how it played.")
	feedback.size_flags_vertical = SIZE_SHRINK_CENTER
	feedback.pressed.connect(feedback_pressed.emit)
	Look.make_main(feedback)
	top.add_child(feedback)
	var away := Look.button("×", "Close the summary. The Summary button at the top opens it again.")
	away.size_flags_vertical = SIZE_SHRINK_CENTER
	away.pressed.connect(hide)
	top.add_child(away)
	_scroll = ScrollContainer.new()
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	column.add_child(_scroll)
	# The numbers down the right keep clear of the scroll bar.
	_inside = MarginContainer.new()
	_inside.size_flags_horizontal = SIZE_EXPAND_FILL
	_inside.add_theme_constant_override("margin_right", Look.SCROLL_BAR)
	_inside.minimum_size_changed.connect(_fit)
	_scroll.add_child(_inside)
	_body = VBoxContainer.new()
	_body.add_theme_constant_override("separation", 3)
	_inside.add_child(_body)
	hide()


## Shows how a world went that has ended.
func open(state: WorldState) -> void:
	for child in _body.get_children():
		_body.remove_child(child)
		child.queue_free()
	var result: Dictionary = state.summary.get("result", {})
	_title.text = str(result.get("title", "The scenario is over"))
	_title.add_theme_color_override("font_color", COLOURS.get(result.get("finish", ""), Look.TEXT))
	_said = PackedStringArray([_title.text])
	_say("%s. Ended at %s." % [state.world.get("name", ""), WorldState.time_text(float(state.clock.get("now", 0)))], Look.DIM)
	_say(str(result.get("why", "")))
	_say(" ".join(PackedStringArray(result.get("conditions", []))))
	_tell_sides(state.summary, result.get("tiers", []))
	if not result.is_empty():
		_tell_changes(state, result.get("changed", []))
	_tell_units(state)
	_scroll.scroll_vertical = 0
	show()
	_fit()


## Gives the card a part of the screen: it stands in its middle, no bigger
## than it needs.
func fit(room: Rect2) -> void:
	_room = room
	_fit()


## Everything the card says, for checks.
func full_text() -> String:
	return "\n".join(_said).replace("\u00a0", " ")


## What the two sides hold of the objectives, and kept of their strength.
func _tell_sides(summary: Dictionary, tiers: Array) -> void:
	var contested := tiers.any(func(tier: Dictionary) -> bool: return int(tier.get("contested", 0)) > 0)
	var heads: Array[String] = ["", "Your side", "The enemy"]
	if contested:
		heads.append("Contested")
	var table := _table(heads)
	for tier: Dictionary in tiers:
		var total := int(tier.get("total", 0))
		var row: Array[String] = ["%s objectives" % Describe.sentence(str(tier.get("tier", "")))]
		for whose: String in ["held", "enemy"]:
			row.append("%d of %d" % [int(tier.get(whose, 0)), total])
		if contested:
			row.append(_count(int(tier.get("contested", 0))))
		_add_row(table, row)
	if summary.has("kept"):
		var row: Array[String] = ["Strength kept", _kept(summary.kept), _kept(summary.enemy_kept) if summary.has("enemy_kept") else "not known"]
		if contested:
			row.append("")
		_add_row(table, row)[0].tooltip_text = STRENGTH_TIP


## The objectives that changed hands, each with when it did.
func _tell_changes(state: WorldState, changed: Array) -> void:
	_add_heading("Objectives that changed hands")
	if changed.is_empty():
		_say("None did.")
	for change: Dictionary in changed:
		var index := int(change.get("objective", -1))
		var objective: Dictionary = state.objectives[index] if index >= 0 and index < state.objectives.size() else {}
		_say("%s (%s): %s." % [objective.get("name", "An objective"), objective.get("tier", ""), change.get("how", "")])


## What each of the side's units went through, and how it stands.
func _tell_units(state: WorldState) -> void:
	_add_heading("Your units")
	var table := _table(["", "At the end", "Contacts", "Exchanges", "Strength lost", "Moved"])
	(table.get_child(4) as Label).tooltip_text = STRENGTH_TIP
	for day: Dictionary in state.summary.get("units", []):
		var id := str(day.get("unit", ""))
		var own := state.unit(id)
		var moved := float(day.get("moved_m", 0))
		var row: Array[String] = [
			"%s, %s" % [id, own.get("name", "")],
			_stands(own),
			_count(int(day.get("contacts", 0))),
			_count(int(day.get("exchanges", 0))),
			_lost(int(day.get("lost", 0)), int(day.get("regained", 0))),
			Describe.distance(moved) if moved > 0.0 else NONE,
		]
		_add_row(table, row)


## How a unit is at the end: `fresh`, or `pressured, shaken`, unless it is
## not on the map.
static func _stands(own: Dictionary) -> String:
	match str(own.get("status", "")):
		"coming":
			return "never came"
		"left":
			return "left the map"
	var strength := str(own.get("strength", ""))
	var readiness := str(own.get("readiness", "steady"))
	return strength if readiness == "steady" else "%s, %s" % [strength, readiness]


## A side's strength at the end, as a share of what it had to start with:
## `74% (20 of 27 points)`.
static func _kept(strength: Dictionary) -> String:
	var points := int(strength.get("points", 0))
	var of := int(strength.get("of", 0))
	return "%d%% (%d of %d points)" % [roundi(100.0 * points / maxi(of, 1)), points, of]


## The steps of strength a unit lost, and those it got back.
static func _lost(lost: int, regained: int) -> String:
	if lost == 0:
		return NONE
	var text := "1 step" if lost == 1 else "%d steps" % lost
	return "%s, %d back" % [text, regained] if regained > 0 else text


static func _count(number: int) -> String:
	return str(number) if number > 0 else NONE


## Adds a paragraph, unless there is nothing to say.
func _say(text: String, colour := Look.TEXT) -> void:
	if text == "":
		return
	_body.add_child(Look.paragraph(Look.unbroken(text), Look.BODY, colour))
	_said.append(text)


func _add_heading(text: String) -> void:
	var above := Control.new()
	above.custom_minimum_size.y = ABOVE_HEADING
	_body.add_child(above)
	_body.add_child(Look.heading(text))
	_said.append(text)


## Adds a table with these columns, the first of which takes the room that
## the others leave.
func _table(heads: Array[String]) -> GridContainer:
	var table := GridContainer.new()
	table.columns = heads.size()
	table.add_theme_constant_override("h_separation", 18)
	table.add_theme_constant_override("v_separation", 3)
	_body.add_child(table)
	_add_row(table, heads, Look.SMALL, Look.DIM)
	return table


## Adds a row to a table, and gives back its cells.
func _add_row(table: GridContainer, cells: Array[String], font_size := Look.BODY, colour := Look.TEXT) -> Array[Label]:
	var row: Array[Label] = []
	for i in cells.size():
		var cell := Look.label(cells[i], font_size, colour)
		cell.mouse_filter = MOUSE_FILTER_PASS
		if i == 0:
			cell.size_flags_horizontal = SIZE_EXPAND_FILL
			cell.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		else:
			cell.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
		table.add_child(cell)
		row.append(cell)
	_said.append(" | ".join(PackedStringArray(cells)))
	return row


## Takes the height that what it says needs, as far as there is room.
func _fit() -> void:
	if not visible or not _room.has_area():
		return
	var rest := get_combined_minimum_size().y - _scroll.custom_minimum_size.y
	_scroll.custom_minimum_size.y = minf(_inside.get_combined_minimum_size().y, maxf(_room.size.y - rest, LEAST_BODY))
	size = Vector2(minf(WIDTH, _room.size.x), 0.0)
	position = _room.position + ((_room.size - size) / 2.0).max(Vector2.ZERO)


func _unhandled_key_input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if visible and key != null and key.pressed and key.keycode == KEY_ESCAPE:
		hide()
		get_viewport().set_input_as_handled()
