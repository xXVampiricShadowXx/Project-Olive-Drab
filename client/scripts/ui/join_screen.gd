# SPDX-License-Identifier: AGPL-3.0-or-later
## The first screen, over the map: play alone, in a world on this computer
## ([SoloPanel]); or join a world with the invite code its host gave, or
## take a seat again that this computer kept; or look at the map alone.
class_name JoinScreen
extends PanelContainer

signal join_requested(address: String, invite: String, player: String)
signal rejoin_requested(seat: Dictionary)
signal forget_requested(key: String)
signal look_requested

## The address to try first: a world served on this computer.
const DEFAULT_ADDRESS := "127.0.0.1"
const WIDTH := 1040.0
## Room between what is on the left and what is on the right.
const BETWEEN := 24
## How much of the list of seats shows at once; it scrolls beyond that.
const MOST_OF_LIST := 150.0

## Playing alone, on the left, for the main screen to fill.
var solo: SoloPanel
## The display's menu, for the main screen to give its settings.
var display: DisplayMenu
var _address: LineEdit
var _invite: LineEdit
var _player: LineEdit
var _join: Button
var _status: Label
var _seats_heading: Label
var _seats_list: ScrollContainer
var _seats: VBoxContainer
var _busy := false


func _ready() -> void:
	# In the middle of the screen, growing both ways from there as it
	# fills.
	anchor_left = 0.5
	anchor_right = 0.5
	anchor_top = 0.5
	anchor_bottom = 0.5
	grow_horizontal = GROW_DIRECTION_BOTH
	grow_vertical = GROW_DIRECTION_BOTH
	custom_minimum_size.x = WIDTH
	theme = Look.theme()
	add_theme_stylebox_override("panel", Look.panel(22.0))
	var whole := VBoxContainer.new()
	whole.add_theme_constant_override("separation", 16)
	add_child(whole)
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 10)
	whole.add_child(top)
	var name_of_game := Look.heading("Olive Drab", 30)
	name_of_game.size_flags_horizontal = SIZE_EXPAND_FILL
	top.add_child(name_of_game)
	var look := Button.new()
	look.text = "Look at the map alone"
	look.size_flags_vertical = SIZE_SHRINK_CENTER
	look.pressed.connect(look_requested.emit)
	top.add_child(look)
	display = DisplayMenu.new()
	display.size_flags_vertical = SIZE_SHRINK_CENTER
	top.add_child(display)
	var sides := HBoxContainer.new()
	sides.add_theme_constant_override("separation", BETWEEN)
	whole.add_child(sides)
	solo = SoloPanel.new()
	solo.size_flags_horizontal = SIZE_EXPAND_FILL
	sides.add_child(solo)
	sides.add_child(VSeparator.new())
	sides.add_child(_make_join())
	_status = Look.paragraph("", Look.BODY, Look.DIM)
	whole.add_child(_status)
	show_seats([])


## The right of the screen: joining a world that somebody serves.
func _make_join() -> VBoxContainer:
	var column := VBoxContainer.new()
	column.size_flags_horizontal = SIZE_EXPAND_FILL
	column.add_theme_constant_override("separation", 10)
	column.add_child(Look.heading("Join a world"))
	column.add_child(Look.paragraph("Play with others, with the invite code and the address that a world's host gave you."))
	var form := GridContainer.new()
	form.columns = 2
	form.add_theme_constant_override("h_separation", 12)
	form.add_theme_constant_override("v_separation", 8)
	column.add_child(form)
	_address = _field(form, "Server", "127.0.0.1, or the host's address")
	_address.text = DEFAULT_ADDRESS
	_invite = _field(form, "Invite code", "XXXX-XXXX-XXXX")
	_player = _field(form, "Your name", "For the host's list; you may leave it out")
	_join = Button.new()
	_join.text = "Join"
	_join.custom_minimum_size.x = 120.0
	_join.size_flags_horizontal = SIZE_SHRINK_BEGIN
	_join.pressed.connect(_on_join)
	column.add_child(_join)
	_seats_heading = Look.heading("Or take a seat again")
	column.add_child(_seats_heading)
	_seats_list = ScrollContainer.new()
	_seats_list.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_seats_list.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	column.add_child(_seats_list)
	_seats = VBoxContainer.new()
	_seats.size_flags_horizontal = SIZE_EXPAND_FILL
	_seats.add_theme_constant_override("separation", 6)
	_seats.minimum_size_changed.connect(_fit_seats)
	_seats_list.add_child(_seats)
	return column


## Lists the seats this computer kept, the one used last first, and
## fills in the name last used.
func show_seats(seats: Array[Dictionary]) -> void:
	for child in _seats.get_children():
		_seats.remove_child(child)
		child.queue_free()
	_seats_heading.visible = not seats.is_empty()
	_seats_list.visible = not seats.is_empty()
	for seat in seats:
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		var label := Look.paragraph(
			"%s (%s) in %s, at %s"
			% [seat.get("seat", ""), MapStyle.side_name(str(seat.get("side", ""))), seat.get("world", ""), seat.get("address", "")]
		)
		label.size_flags_horizontal = SIZE_EXPAND_FILL
		row.add_child(label)
		var rejoin := Button.new()
		rejoin.text = "Take it again"
		rejoin.pressed.connect(func() -> void: rejoin_requested.emit(seat))
		row.add_child(rejoin)
		var forget := Button.new()
		forget.text = "Forget"
		forget.tooltip_text = "Forget this seat on this computer. Its host can invite you again."
		forget.pressed.connect(func() -> void: forget_requested.emit(str(seat.get("key", ""))))
		row.add_child(forget)
		_seats.add_child(row)
	if not seats.is_empty() and _player.text == "":
		_player.text = str(seats[0].get("player", ""))
	_set_buttons()


## Says how joining goes, or what went wrong.
func show_status(text: String, is_error := false) -> void:
	_status.text = text
	_status.add_theme_color_override("font_color", Look.ERROR if is_error else Look.DIM)


## While joining, or while a world starts, the buttons that do either wait.
func set_busy(busy: bool) -> void:
	_busy = busy
	solo.set_busy(busy)
	_set_buttons()


## What the screen says of how joining goes, for checks.
func status_text() -> String:
	return _status.text


func _fit_seats() -> void:
	_seats_list.custom_minimum_size.y = minf(_seats.get_combined_minimum_size().y, MOST_OF_LIST)


func _set_buttons() -> void:
	_join.disabled = _busy
	for row in _seats.get_children():
		for child in row.get_children():
			if child is Button:
				(child as Button).disabled = _busy


func _field(form: GridContainer, title: String, hint: String) -> LineEdit:
	form.add_child(Look.label(title))
	var field := LineEdit.new()
	field.placeholder_text = hint
	field.size_flags_horizontal = SIZE_EXPAND_FILL
	field.text_submitted.connect(func(_text: String) -> void: _on_join())
	form.add_child(field)
	return field


func _on_join() -> void:
	if _busy:
		return
	if _address.text.strip_edges() == "":
		show_status("Write the server's address: the world's host gives it with the invite code.", true)
		return
	if _invite.text.strip_edges() == "":
		show_status("Write the invite code the world's host gave you.", true)
		return
	join_requested.emit(_address.text, _invite.text, _player.text)
