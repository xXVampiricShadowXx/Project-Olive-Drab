# SPDX-License-Identifier: AGPL-3.0-or-later
## A contact the side's units are in, on a card: when the next exchange
## comes, each unit in it and its instruction, the enemy as last reported,
## what the last exchange did, and the units near it that are not in it.
## A unit in it can be picked, and the card folded to its first lines.
##
## It stands out while a unit of the seat's in it has no instruction: it
## needs one before the next exchange.
class_name ContactCard
extends PanelContainer

## The player asked to see the contact on the map.
signal shown(number: int)
## The player picked one of the units in it.
signal unit_picked(id: String)

## The contact's number.
var number := 0
var _state: WorldState
var _folded := false
var _edge: StyleBoxFlat
var _title: Label
var _fold: Button
var _next: Label
var _body: VBoxContainer
var _units: VBoxContainer
var _enemies: VBoxContainer
var _last: Label
var _results: Label
var _near: Label
## The row of each unit, by its id, and the line of each enemy unit, by
## its label.
var _unit_rows := {}
var _enemy_lines := {}


func _init(contact_number: int) -> void:
	number = contact_number


func _ready() -> void:
	_edge = Look.card(Look.CONTACT)
	add_theme_stylebox_override("panel", _edge)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 3)
	add_child(column)
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 4)
	column.add_child(head)
	_title = Look.label("", Look.BODY, Look.CONTACT)
	_title.size_flags_horizontal = SIZE_EXPAND_FILL
	_title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_title.mouse_filter = MOUSE_FILTER_PASS
	head.add_child(_title)
	var show_it := Look.button("Show", "Pick a unit in it, and show the whole contact on the map.")
	Look.make_small(show_it)
	show_it.pressed.connect(func() -> void: shown.emit(number))
	head.add_child(show_it)
	_fold = Look.button("")
	Look.make_small(_fold)
	_fold.custom_minimum_size.x = 26.0
	_fold.pressed.connect(func() -> void: fold(not _folded))
	head.add_child(_fold)
	_next = Look.paragraph("", Look.BODY - 1)
	column.add_child(_next)
	_body = VBoxContainer.new()
	_body.add_theme_constant_override("separation", 3)
	column.add_child(_body)
	_units = _list(2)
	_enemies = _list(1)
	_last = Look.paragraph("", Look.SMALL, Look.HEADING)
	_last.mouse_filter = MOUSE_FILTER_PASS
	_body.add_child(_last)
	_results = Look.paragraph("", Look.SMALL)
	_body.add_child(_results)
	_near = Look.paragraph("", Look.SMALL, Look.DIM)
	_near.mouse_filter = MOUSE_FILTER_PASS
	_near.tooltip_text = ContactWords.JOINS
	_body.add_child(_near)
	fold(false)


## Folds the card to its first lines, or opens it again.
func fold(folded: bool) -> void:
	_folded = folded
	_body.visible = not folded
	_fold.text = "+" if folded else "–"
	_fold.tooltip_text = "Show all of it." if folded else "Fold it to two lines."
	if _state != null:
		write(_state, _state.now(Time.get_ticks_msec()))


## Whether the card is folded.
func is_folded() -> bool:
	return _folded


## Writes how the contact stands at the world's time `t`.
func write(state: WorldState, t: float) -> void:
	_state = state
	var contact := state.contact(number)
	if contact.is_empty():
		return
	var units := state.units_in(number)
	var waits := not state.awaiting(number).is_empty()
	var ids: Array[String] = []
	for own in units:
		ids.append(str(own.get("id", "")))
	_edge.border_color = Look.CONTACT if waits else Look.CALM
	_set_text(_title, "Contact %d: %s" % [number, Describe.listed(ids)] if _folded else "Contact %d" % number)
	var opened := float(contact.get("opened", t))
	_title.tooltip_text = "It began at %s, %s ago." % [WorldState.clock_text(opened, t), WorldState.span_text(t - opened)]
	var next := ContactWords.next(state, contact, t)
	if waits and _folded:
		next += ". %s" % ContactWords.needs(state, contact)
	_set_text(_next, next)
	_next.add_theme_color_override("font_color", Look.CONTACT if waits else Look.TEXT)
	if _folded:
		return
	_write_units(state, contact, units, ids)
	_write_enemies(state, contact, t)
	_set_text(_last, ContactWords.last(state, contact, t))
	_last.tooltip_text = ContactWords.dice(contact)
	_set_text(_results, "\n".join(ContactWords.results(contact)))
	_set_text(_near, ContactWords.near(contact))


## Everything the card says, a line for each part that shows, for checks.
func full_text() -> String:
	var lines := PackedStringArray([_title.text, _next.text])
	if not _folded:
		for id: String in _unit_rows:
			lines.append((_unit_rows[id] as Button).text)
		for label: String in _enemy_lines:
			lines.append((_enemy_lines[label] as Label).text)
		for label: Label in [_last, _results, _near]:
			if label.visible:
				lines.append(label.text)
	return "\n".join(lines).replace("\u00a0", " ")


func _write_units(state: WorldState, contact: Dictionary, units: Array[Dictionary], ids: Array[String]) -> void:
	if _unit_rows.keys() != ids:
		_clear(_units, _unit_rows)
		for id in ids:
			var row := Look.button("", "Pick %s and see its orders." % id if state.commands(id) else "Another seat of your side's commands %s." % id)
			Look.make_small(row)
			row.alignment = HORIZONTAL_ALIGNMENT_LEFT
			row.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			row.pressed.connect(func() -> void: unit_picked.emit(id))
			_units.add_child(row)
			_unit_rows[id] = row
	for own in units:
		var id := str(own.get("id", ""))
		var row: Button = _unit_rows[id]
		var said := Look.unbroken(ContactWords.unit(state, contact, own))
		if row.text != said:
			row.text = said
		var needs := state.commands(id) and (own.get("on_contact", {}) as Dictionary).is_empty()
		row.add_theme_color_override("font_color", Look.CONTACT if needs else Look.TEXT)


func _write_enemies(state: WorldState, contact: Dictionary, t: float) -> void:
	var labels: Array = contact.get("enemies", [])
	if _enemy_lines.keys() != labels:
		_clear(_enemies, _enemy_lines)
		for label: String in labels:
			var line := Look.paragraph("", Look.SMALL)
			_enemies.add_child(line)
			_enemy_lines[label] = line
	for label: String in labels:
		var line: Label = _enemy_lines[label]
		_set_text(line, ContactWords.enemy(state, contact, label, t))
		var seen := bool(state.enemy(label).get("in_view", false))
		line.add_theme_color_override("font_color", Look.HOSTILE if seen else Look.HOSTILE.darkened(0.2))


func _list(separation: int) -> VBoxContainer:
	var list := VBoxContainer.new()
	list.add_theme_constant_override("separation", separation)
	_body.add_child(list)
	return list


func _clear(list: VBoxContainer, rows: Dictionary) -> void:
	for child in list.get_children():
		list.remove_child(child)
		child.queue_free()
	rows.clear()


## Writes a label's text, and hides it while it has none.
func _set_text(label: Label, said: String) -> void:
	var whole := Look.unbroken(said)
	if label.text != whole:
		label.text = whole
	label.visible = said != ""
