# SPDX-License-Identifier: AGPL-3.0-or-later
## The panel for giving the picked unit an order, at the foot of the map
## beside the side panel: what the unit is to do, where, and what it does
## on contact. Right-clicking the map moves it there.
##
## Nothing goes to the server until the player sends the order. The
## server takes it, under a name such as `N1-3`, or refuses it with a
## reason, and the panel says which.
class_name OrdersPanel
extends PanelContainer

## The player sent an order: pass it on, and give back what came of
## sending it with [method sent].
signal send_requested(order: Dictionary)

const WIDTH := 540.0
## The longest a deliberate move may be made to take, in minutes.
const MOST_MINUTES := 24 * 60
## What each action's button says.
const ACTION_NAMES := {"move": "Move", "hold": "Hold", "observe": "Observe", "reorganize": "Reorganize", "leave": "Leave"}

var state: WorldState
var frame := {}
## The order being written, or null while the panel is hidden.
var draft: OrderDraft
## Whether the next click on the map is where the unit withdraws to.
var picking_withdraw := false

var _title: Label
var _note: Label
var _body: VBoxContainer
var _actions := {}
var _leave_row: HBoxContainer
var _ways: OptionButton
var _summary: Label
var _hint: Label
var _minutes_label: Label
var _minutes: SpinBox
var _purpose: LineEdit
var _response: OptionButton
## What the response chosen means, and when it withdraws instead.
var _response_help: Label
var _withdraw_label: Label
var _withdraw_at: OptionButton
var _withdraw_row: HBoxContainer
var _withdraw_to: Label
var _pick: Button
var _clear_withdraw: Button
var _status: Label
var _send: Button
## Orders sent and not answered yet, by the number the session gave each:
## the draft that was sent.
var _waiting := {}
## The last word on each unit's orders, to show when it is picked again:
## its `text` and `colour`.
var _answers := {}


func _ready() -> void:
	anchor_left = 1.0
	anchor_right = 1.0
	anchor_top = 1.0
	anchor_bottom = 1.0
	offset_right = -SidePanel.WIDTH - 10.0
	offset_left = offset_right - WIDTH
	grow_horizontal = GROW_DIRECTION_BEGIN
	grow_vertical = GROW_DIRECTION_BEGIN
	keep_clear_of(10.0)
	theme = Look.theme()
	add_theme_stylebox_override("panel", Look.panel(12.0))
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 8)
	add_child(column)
	_title = Look.heading("")
	column.add_child(_title)
	_note = Look.paragraph("", Look.BODY, Look.DIM)
	column.add_child(_note)
	_body = VBoxContainer.new()
	_body.add_theme_constant_override("separation", 8)
	column.add_child(_body)

	var buttons := HBoxContainer.new()
	buttons.add_theme_constant_override("separation", 4)
	_body.add_child(buttons)
	var group := ButtonGroup.new()
	group.allow_unpress = false
	for action: String in OrderDraft.ACTIONS:
		var button := Look.button(ACTION_NAMES[action])
		button.toggle_mode = true
		button.button_group = group
		button.size_flags_horizontal = SIZE_EXPAND_FILL
		button.pressed.connect(_on_action.bind(action))
		buttons.add_child(button)
		_actions[action] = button

	_hint = Look.paragraph("", Look.SMALL, Look.DIM)
	_body.add_child(_hint)
	_leave_row = _row(_body, "Leave by")
	_ways = _option([])
	_ways.item_selected.connect(_on_way)
	_leave_row.add_child(_ways)
	_summary = Look.paragraph()
	_body.add_child(_summary)
	_body.add_child(HSeparator.new())

	var contact := _row(_body, "On contact")
	var responses: Array[String] = ["No instruction"]
	for response: String in OrderDraft.RESPONSES:
		responses.append(Describe.sentence(Describe.response(response)))
	_response = _option(responses)
	for i in OrderDraft.RESPONSES.size():
		_response.set_item_tooltip(i + 1, OrderDraft.RESPONSE_HELP[OrderDraft.RESPONSES[i]])
	_response.item_selected.connect(_on_response)
	contact.add_child(_response)
	_withdraw_label = _label("Withdraw", 0.0)
	contact.add_child(_withdraw_label)
	var strengths: Array[String] = ["only if broken"]
	for strength: String in OrderDraft.WITHDRAW_AT:
		strengths.append("when %s" % strength)
	_withdraw_at = _option(strengths)
	_withdraw_at.tooltip_text = "Withdraw instead once its strength falls this far."
	_withdraw_at.item_selected.connect(_on_withdraw_at)
	contact.add_child(_withdraw_at)
	_response_help = Look.paragraph("", Look.SMALL, Look.DIM)
	_body.add_child(_response_help)

	_withdraw_row = _row(_body, "Withdraw to")
	_withdraw_to = Look.label()
	_withdraw_to.size_flags_horizontal = SIZE_EXPAND_FILL
	_withdraw_row.add_child(_withdraw_to)
	_pick = Look.button("Pick on map", "Then click the map where it withdraws to.")
	_pick.pressed.connect(_on_pick)
	_withdraw_row.add_child(_pick)
	_clear_withdraw = Look.button("Clear", "Let it withdraw to the safest place it finds.")
	_clear_withdraw.pressed.connect(_on_clear_withdraw)
	_withdraw_row.add_child(_clear_withdraw)
	_body.add_child(HSeparator.new())

	var pace := HBoxContainer.new()
	pace.add_theme_constant_override("separation", 8)
	_body.add_child(pace)
	_minutes_label = _label("Take at least")
	pace.add_child(_minutes_label)
	_minutes = SpinBox.new()
	_minutes.max_value = MOST_MINUTES
	_minutes.step = 5
	_minutes.suffix = "min"
	_minutes.tooltip_text = "A deliberate move: 0 for as quick as it can go."
	_minutes.value_changed.connect(_on_minutes)
	pace.add_child(_minutes)
	pace.add_child(_label("Intent", 0.0))
	_purpose = LineEdit.new()
	_purpose.placeholder_text = "What it is for, if you like"
	_purpose.size_flags_horizontal = SIZE_EXPAND_FILL
	_purpose.text_changed.connect(_on_purpose)
	_purpose.text_submitted.connect(func(_text: String) -> void: send())
	pace.add_child(_purpose)

	var foot := HBoxContainer.new()
	foot.add_theme_constant_override("separation", 8)
	_body.add_child(foot)
	_status = Look.paragraph()
	_status.size_flags_horizontal = SIZE_EXPAND_FILL
	_status.size_flags_vertical = SIZE_SHRINK_CENTER
	foot.add_child(_status)
	_send = Look.button("Send order", "Send the order to the server.")
	_send.custom_minimum_size.x = 130.0
	_send.size_flags_vertical = SIZE_SHRINK_END
	Look.make_main(_send)
	_send.pressed.connect(send)
	foot.add_child(_send)
	hide()


## Keeps the panel's foot this far above the map's credit, which must
## stay in sight, as `MapOverlay.corner_height` gives it.
func keep_clear_of(height: float) -> void:
	offset_top = -height
	offset_bottom = -height


## Shows the panel for one of the seat's units, with a new order for it,
## or hides it for an empty id or a unit another seat commands. The unit
## picked again keeps the order being written.
func show_unit(world_state: WorldState, map_frame: Dictionary, id: String) -> void:
	var same := draft != null and draft.unit == id and state == world_state
	if state != world_state:
		# Another world, or the same one joined again: what was sent before
		# is behind it.
		_waiting.clear()
		_answers.clear()
	state = world_state
	frame = map_frame
	picking_withdraw = false
	if id == "" or state == null or not state.commands(id) or state.unit(id).is_empty():
		draft = null
		hide()
		return
	if not same:
		draft = OrderDraft.for_unit(state.unit(id))
	_fill_ways()
	_write_help()
	show()
	refresh()


## Shows the unit as it is now: whether it can take orders, and the
## order being written, which is left as it is.
func refresh() -> void:
	if draft == null or state == null:
		return
	var own := state.unit(draft.unit)
	_title.text = "Orders for %s, %s" % [draft.unit, own.get("name", "")]
	var note := ""
	match str(own.get("status", "")):
		"coming":
			var comes := WorldState.clock_text(float(own.get("arrives", 0)), state.now(Time.get_ticks_msec()), false)
			note = "It comes onto the map at %s, and can take orders once it is there." % comes
		"left":
			note = "It has left the map."
	_note.text = note
	_note.visible = note != ""
	_body.visible = note == ""
	_fill()


## Moves the unit to a place on the map, in metres east and north of its
## south-west corner, or adds a place to pass on the way: the player
## right-clicked it. False when the panel takes no orders now.
func place(point: Vector2, add_stop := false) -> bool:
	if not _taking_orders():
		return false
	draft.move_to(point, add_stop)
	_fill()
	return true


## Sets where the unit withdraws to, while picking it. False when not
## picking.
func pick(point: Vector2) -> bool:
	if not picking_withdraw or not _taking_orders():
		return false
	picking_withdraw = false
	draft.set_withdraw_to(point)
	_fill()
	return true


## Stops picking where it withdraws to, or else starts the order again.
func cancel() -> void:
	if draft == null:
		return
	if picking_withdraw:
		picking_withdraw = false
	else:
		draft = OrderDraft.for_unit(state.unit(draft.unit))
	_fill()


## Sends the order, if it is ready.
func send() -> void:
	if not _taking_orders() or draft.missing(frame) != "":
		return
	picking_withdraw = false
	send_requested.emit(draft.to_order(frame))


## What came of sending the order: the number its answer will carry, or
## 0 when it could not go.
func sent(reference: int) -> void:
	if reference == 0:
		_answers[draft.unit] = {"text": "Not sent: the seat is not held just now. The client is taking it again.", "colour": Look.ERROR}
	else:
		_waiting[reference] = draft
		_answers[draft.unit] = {"text": "Sent. Waiting for the server…", "colour": Look.DIM}
	_fill()


## The server's answer to an order: taken, under its name, or refused,
## with the reason. Gives back the unit the order was for, or empty for
## an answer to no order sent from here.
func take_answer(reference: int, taken: bool, text: String) -> String:
	if not _waiting.has(reference):
		return ""
	var sent_draft: OrderDraft = _waiting[reference]
	_waiting.erase(reference)
	var unit := sent_draft.unit
	if taken:
		var at := WorldState.time_text(state.now(Time.get_ticks_msec()), true).get_slice(" ", 1)
		_answers[unit] = {"text": "Order %s taken at %s." % [text, at], "colour": Look.GOOD}
		if draft == sent_draft:
			# The next order starts from the instruction this one gave.
			draft = OrderDraft.for_unit(state.unit(unit))
			draft.response = sent_draft.response
			draft.withdraw_at = sent_draft.withdraw_at
			draft.has_withdraw_to = sent_draft.has_withdraw_to
			draft.withdraw_to = sent_draft.withdraw_to
			draft.withdraw_to_grid = sent_draft.withdraw_to_grid
	else:
		_answers[unit] = {"text": "Refused: %s." % Describe.sentence(text), "colour": Look.ERROR}
	_fill()
	return unit


## What the panel says of the last order sent, for checks.
func status_text() -> String:
	return _status.text


## Whether an order can be written now: for a unit of the seat's, on the
## map.
func _taking_orders() -> bool:
	return visible and draft != null and _body.visible


## Writes the draft into the controls, without their signals, and says
## what it is and what it still needs.
func _fill() -> void:
	if draft == null:
		return
	for action: String in _actions:
		(_actions[action] as Button).set_pressed_no_signal(draft.action == action)
	_leave_row.visible = draft.action == "leave"
	_ways.select(_way_index(draft.by))
	_minutes_label.visible = draft.moves()
	_minutes.visible = draft.moves()
	# Not while the player is typing in it.
	if not _minutes.get_line_edit().has_focus():
		_minutes.set_value_no_signal(draft.at_least_minutes)
	if _purpose.text != draft.purpose:
		_purpose.text = draft.purpose
	_response.select(OrderDraft.RESPONSES.find(draft.response) + 1)
	_withdraw_at.select(OrderDraft.WITHDRAW_AT.find(draft.withdraw_at) + 1)
	# A limit goes with a response that fights on; a place to withdraw to,
	# with any.
	var instructed := draft.response != ""
	var fights := instructed and draft.response != "withdraw"
	_withdraw_label.visible = fights
	_withdraw_at.visible = fights
	_response_help.text = _response_help_text()
	_withdraw_row.visible = instructed
	_clear_withdraw.visible = draft.has_withdraw_to
	_withdraw_to.text = "the safest place it finds"
	if draft.has_withdraw_to:
		_withdraw_to.text = draft.withdraw_to_grid
		if _withdraw_to.text == "":
			_withdraw_to.text = GridRef.of(frame, draft.withdraw_to.x, draft.withdraw_to.y)
	var missing := draft.missing(frame)
	_summary.text = "\n".join(_summary_lines())
	_summary.visible = _summary.text != ""
	_send.disabled = missing != ""
	_hint.text = _hint_text(missing)
	# What came of the last order, or else how to send this one.
	var answer: Dictionary = _answers.get(draft.unit, {"text": "" if missing != "" else "Enter sends it too.", "colour": Look.DIM})
	_status.text = answer.text
	_status.add_theme_color_override("font_color", answer.colour)


## What the response chosen means, and when it withdraws instead.
func _response_help_text() -> String:
	if draft.response == "":
		return "Without an instruction, it holds at each exchange, or withdraws if it is depleted, or shaken and outnumbered."
	var text: String = OrderDraft.RESPONSE_HELP[draft.response]
	if draft.response != "withdraw":
		text += " " + OrderDraft.WITHDRAW_AT_HELP.get(draft.withdraw_at, OrderDraft.WITHDRAW_AT_HELP[""])
	return text


## Where the order sends the unit, once the player has said, and the move
## it would cut short. The rest of the order the controls show.
func _summary_lines() -> PackedStringArray:
	var lines := PackedStringArray()
	if draft.moves() and draft.missing(frame) == "":
		lines.append(draft.describe(frame)[0])
	var route: Dictionary = state.unit(draft.unit).get("route", {})
	if draft.action != "" and not route.is_empty():
		lines.append("This replaces its move to %s." % (route.get("to", {}) as Dictionary).get("grid", ""))
	return lines


## What the order still needs, or what the player can do with it now.
func _hint_text(missing: String) -> String:
	if picking_withdraw:
		return "Click the map where it withdraws to. Esc stops."
	if missing != "":
		return missing
	if state.unit(draft.unit).has("contact"):
		if draft.action == "hold":
			return "In contact, it stands where it is now, and its instruction counts from the next exchange."
		return "In contact, this waits until the contact is over. Its instruction counts from the next exchange."
	if draft.action == "move":
		return "Right-click to move it elsewhere. Shift + right-click adds a place to pass."
	return OrderDraft.action_help(draft.action, state.rules)


## Says what each order means, with the numbers of the world's rules.
func _write_help() -> void:
	for action: String in _actions:
		(_actions[action] as Button).tooltip_text = OrderDraft.action_help(action, state.rules)
	if _ways.item_count == 0:
		(_actions.leave as Button).tooltip_text = "Your side has no ways off this map."
	_response.tooltip_text = ("What it does at each exchange with the enemy. %s" % OrderDraft.exchange_help(state.rules)).strip_edges()


func _fill_ways() -> void:
	_ways.clear()
	for way: Dictionary in state.side.get("ways", []):
		_ways.add_item(str(way.get("name", "")))
	(_actions.leave as Button).disabled = _ways.item_count == 0


func _way_index(way: String) -> int:
	for i in _ways.item_count:
		if _ways.get_item_text(i) == way:
			return i
	return -1


func _on_action(action: String) -> void:
	if draft == null:
		return
	match action:
		"move":
			draft.action = "move"
		"leave":
			draft.leave_by(_ways.get_item_text(maxi(_ways.selected, 0)) if _ways.item_count > 0 else "")
		_:
			draft.stand(action)
	_fill()


func _on_way(index: int) -> void:
	draft.leave_by(_ways.get_item_text(index))
	_fill()


func _on_minutes(value: float) -> void:
	draft.at_least_minutes = int(value)
	_fill()


func _on_purpose(text: String) -> void:
	draft.purpose = text


func _on_response(index: int) -> void:
	draft.response = "" if index == 0 else OrderDraft.RESPONSES[index - 1]
	if draft.response in ["", "withdraw"]:
		draft.withdraw_at = ""
	if draft.response == "":
		draft.clear_withdraw_to()
	_fill()


func _on_withdraw_at(index: int) -> void:
	draft.withdraw_at = "" if index == 0 else OrderDraft.WITHDRAW_AT[index - 1]
	_fill()


func _on_pick() -> void:
	picking_withdraw = true
	_fill()


func _on_clear_withdraw() -> void:
	draft.clear_withdraw_to()
	_fill()


func _unhandled_key_input(event: InputEvent) -> void:
	if not visible or not event.is_pressed():
		return
	var key := event as InputEventKey
	if key == null:
		return
	match key.keycode:
		KEY_ENTER, KEY_KP_ENTER:
			send()
			get_viewport().set_input_as_handled()
		KEY_ESCAPE:
			cancel()
			get_viewport().set_input_as_handled()


func _row(parent: Container, title: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(_label(title))
	parent.add_child(row)
	return row


## A field's name, as wide as the others down the left unless `width` is
## 0.
func _label(title: String, width := 100.0) -> Label:
	var label := Look.label(title)
	label.custom_minimum_size.x = width
	return label


func _option(items: Array[String]) -> OptionButton:
	var option := OptionButton.new()
	option.focus_mode = FOCUS_NONE
	# The options in a row share its width, whatever they say.
	option.fit_to_longest_item = false
	option.clip_text = true
	option.size_flags_horizontal = SIZE_EXPAND_FILL
	for item in items:
		option.add_item(item)
	return option
