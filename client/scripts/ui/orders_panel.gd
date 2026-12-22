# SPDX-License-Identifier: AGPL-3.0-or-later
## The panel for giving the picked unit an order, at the foot of the map
## beside the side panel: what the unit is to do, where, what it does on
## contact, and what becomes of its move afterwards. Right-clicking the
## map moves it there.
##
## The order goes to the server once the player sends it. The server takes
## it, under a name such as `N1-3`, or refuses it with a reason, and the
## panel says which. While the player writes it, the panel asks the server
## what it would do, and shows the answer ([PreviewWords]); the map shows
## the way it would take ([WorldOverlay]).
class_name OrdersPanel
extends PanelContainer

## The player sent an order: pass it on, and give back what came of
## sending it with [method sent].
signal send_requested(order: Dictionary)
## The panel asks what an order would do: pass the question on, and give
## back what came of asking with [method asked].
signal preview_requested(order: Dictionary)

const WIDTH := 540.0
## The longest a deliberate move may be made to take, in minutes.
const MOST_MINUTES := 24 * 60
## What each action's button says.
const ACTION_NAMES := {
	"instruct": "Carry on", "move": "Move", "hold": "Hold", "observe": "Observe", "reorganize": "Reorganize", "leave": "Leave",
}
## What the panel offers for a move after a contact.
const AFTER_CONTACT_NAMES := {
	"": "Go on, unless an enemy is near its way", "go_on": "Go on, whatever enemy is near", "wait": "Stay, and wait for my orders",
}
## The least height the fields get, however little room there is.
const LEAST_FIELDS := 80.0
## How long after the order changes the panel asks what it would do, in
## seconds, so that it doesn't ask at every step; how long after what the
## side knows changes; and how often it asks besides, for a unit that
## moves, whose way from where it is gets old sooner, and for one that
## stands.
const ASK_AFTER_CHANGE := 0.25
const ASK_AFTER_NEWS := 1.0
const ASK_EVERY_MOVING := 2.0
const ASK_EVERY := 10.0
## How often what the preview says is written again, in seconds, since the
## world's clock runs on.
const WORDS_EVERY := 0.25

var state: WorldState
var frame := {}
## The order being written, or null while the panel is hidden.
var draft: OrderDraft
## Whether the next click on the map is where the unit withdraws to.
var picking_withdraw := false
## What the server says the order would do, as the protocol's `preview`
## has it, or empty until it has said so.
var preview := {}

var _title: Label
var _note: Label
var _body: VBoxContainer
## Everything between the actions and the button that sends the order,
## which scrolls when the panel has no room for it all.
var _scroll: ScrollContainer
var _fields: VBoxContainer
## The most height the panel may take.
var _most := INF
var _actions := {}
var _leave_row: HBoxContainer
var _ways: OptionButton
var _summary: Label
var _preview_lines: VBoxContainer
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
var _after_row: HBoxContainer
var _after: OptionButton
var _status: Label
var _send: Button
## Orders sent and not answered yet, by the number the session gave each:
## the draft that was sent.
var _waiting := {}
## The last word on each unit's orders, to show when it is picked again:
## its `text` and `colour`.
var _answers := {}
## The order to ask about, with only what its preview depends on, or empty
## when there is nothing to ask; the number the answer to the last
## question will carry, or 0 when none is due; why the server gave no
## preview; and the seconds until the panel asks again.
var _question := {}
var _asked := 0
var _no_preview := ""
var _ask_in := INF
var _since_words := 0.0


func _ready() -> void:
	anchor_left = 1.0
	anchor_right = 1.0
	anchor_top = 1.0
	anchor_bottom = 1.0
	offset_right = -SidePanel.WIDTH - 10.0
	offset_left = offset_right - WIDTH
	grow_horizontal = GROW_DIRECTION_BEGIN
	grow_vertical = GROW_DIRECTION_BEGIN
	theme = Look.theme()
	add_theme_stylebox_override("panel", Look.panel(12.0))
	var column := _column()
	add_child(column)
	_title = Look.heading("")
	column.add_child(_title)
	_note = Look.paragraph("", Look.BODY, Look.DIM)
	column.add_child(_note)
	_body = _column()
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

	# The scroll bar goes in the panel's own margin, so that the fields
	# line up with what is above and below them.
	var beyond := MarginContainer.new()
	beyond.add_theme_constant_override("margin_right", -Look.SCROLL_BAR)
	_body.add_child(beyond)
	_scroll = ScrollContainer.new()
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	beyond.add_child(_scroll)
	_fields = _column()
	_fields.size_flags_horizontal = SIZE_EXPAND_FILL
	_fields.minimum_size_changed.connect(_fit_fields)
	_scroll.add_child(_fields)

	_hint = Look.paragraph("", Look.SMALL, Look.DIM)
	_fields.add_child(_hint)
	_leave_row = _row("Leave by")
	_ways = _option([])
	_ways.item_selected.connect(_on_way)
	_leave_row.add_child(_ways)
	_summary = Look.paragraph()
	_fields.add_child(_summary)
	_preview_lines = VBoxContainer.new()
	_preview_lines.add_theme_constant_override("separation", 1)
	_fields.add_child(_preview_lines)
	_fields.add_child(HSeparator.new())

	var contact := _row("On contact")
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
	_fields.add_child(_response_help)

	_withdraw_row = _row("Withdraw to")
	_withdraw_to = Look.label()
	_withdraw_to.size_flags_horizontal = SIZE_EXPAND_FILL
	_withdraw_row.add_child(_withdraw_to)
	_pick = Look.button("Pick on map", "Then click the map where it withdraws to.")
	_pick.pressed.connect(_on_pick)
	_withdraw_row.add_child(_pick)
	_clear_withdraw = Look.button("Clear", "Let it withdraw to the safest place it finds.")
	_clear_withdraw.pressed.connect(_on_clear_withdraw)
	_withdraw_row.add_child(_clear_withdraw)

	_after_row = _row("Afterwards")
	var choices: Array[String] = []
	for choice: String in OrderDraft.AFTER_CONTACT:
		choices.append(AFTER_CONTACT_NAMES[choice])
	_after = _option(choices)
	_after.item_selected.connect(_on_after_contact)
	_after_row.add_child(_after)
	_fields.add_child(HSeparator.new())

	var pace := HBoxContainer.new()
	pace.add_theme_constant_override("separation", 8)
	_fields.add_child(pace)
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
	fit(10.0, INF)
	hide()


## Keeps the panel's foot this far above the foot of the screen, where
## the map's credit must stay in sight, and the panel no higher than
## `most`: its fields scroll when they need more.
func fit(above: float, most: float) -> void:
	offset_top = -above
	offset_bottom = -above
	_most = most
	_fit_fields()


## Shows the panel for one of the seat's units, with a new order for it,
## or hides it for an empty id, for a unit another seat commands, and once
## the world has ended, which takes no more orders. The unit picked again
## keeps the order being written.
func show_unit(world_state: WorldState, map_frame: Dictionary, id: String) -> void:
	var same := draft != null and draft.unit == id and state == world_state
	if state != world_state:
		# Another world, or the same one joined again: what was sent before
		# is behind it.
		_waiting.clear()
		_answers.clear()
		_ask_about({})
	state = world_state
	frame = map_frame
	picking_withdraw = false
	if id == "" or state == null or state.ended() or not state.commands(id) or state.unit(id).is_empty():
		draft = null
		_ask_about({})
		hide()
		return
	if not same:
		draft = OrderDraft.for_unit(state.unit(id), state.takes)
		_scroll.scroll_vertical = 0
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
		draft = OrderDraft.for_unit(state.unit(draft.unit), state.takes)
	_fill()


## What the side knows changed, as [method WorldState.take_update] says:
## shows the unit as it is now, and asks again what the order would do, if
## that may have changed too.
func take_changes(what: Dictionary) -> void:
	if draft == null:
		return
	var news: bool = what.get("all", false) or (what.get("units", []) as Array).has(draft.unit)
	if news:
		refresh()
	for part: String in ["enemies", "holds"]:
		news = news or not (what.get(part, []) as Array).is_empty()
	if (news or what.get("contacts", false)) and not _question.is_empty():
		_ask_in = minf(_ask_in, ASK_AFTER_NEWS)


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
## with the reason. Gives back the order it answers, or null for an answer
## to no order sent from here.
func take_answer(reference: int, taken: bool, text: String) -> OrderDraft:
	if not _waiting.has(reference):
		return null
	var sent_draft: OrderDraft = _waiting[reference]
	_waiting.erase(reference)
	var unit := sent_draft.unit
	if taken:
		var at := WorldState.time_text(state.now(Time.get_ticks_msec()), true).get_slice(" ", 1)
		_answers[unit] = {"text": "Order %s taken at %s." % [text, at], "colour": Look.GOOD}
		if draft == sent_draft:
			# The next order starts from the instructions this one gave.
			draft = OrderDraft.for_unit(state.unit(unit), state.takes)
			draft.after_contact = sent_draft.after_contact if sent_draft.can_go_on() else ""
			draft.response = sent_draft.response
			draft.withdraw_at = sent_draft.withdraw_at
			draft.has_withdraw_to = sent_draft.has_withdraw_to
			draft.withdraw_to = sent_draft.withdraw_to
			draft.withdraw_to_grid = sent_draft.withdraw_to_grid
	else:
		_answers[unit] = {"text": "Refused: %s." % Describe.sentence(text), "colour": Look.ERROR}
	_fill()
	return sent_draft


## What came of asking what the order would do: the number the answer will
## carry, or 0 when the question could not go.
func asked(reference: int) -> void:
	_asked = reference


## The server's answer to what an order would do: the preview, or, with an
## empty one, the reason there is none. An answer that is no longer about
## the order in the panel is let be.
func take_preview(reference: int, answer: Dictionary, reason: String) -> void:
	if reference == 0 or reference != _asked:
		return
	_asked = 0
	preview = answer
	_no_preview = reason
	_write_preview()


## What the panel says of the last order sent, for checks.
func status_text() -> String:
	return _status.text


## What the panel says the order would do, for checks.
func preview_text() -> String:
	var said := PackedStringArray()
	for line: Label in _preview_lines.get_children():
		if line.visible:
			said.append(line.text)
	return "\n".join(said).replace("\u00a0", " ") if _preview_lines.visible else ""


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
	(_actions.instruct as Button).visible = state.takes.has("instruct")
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
	_response_help.text = OrderDraft.response_help(draft.response, draft.withdraw_at)
	_withdraw_row.visible = instructed
	_clear_withdraw.visible = draft.has_withdraw_to
	_withdraw_to.text = "the safest place it finds"
	if draft.has_withdraw_to:
		_withdraw_to.text = draft.withdraw_to_grid
		if _withdraw_to.text == "":
			_withdraw_to.text = GridRef.of(frame, draft.withdraw_to.x, draft.withdraw_to.y)
	_after_row.visible = _may_go_on()
	_after.select(OrderDraft.AFTER_CONTACT.find(draft.after_contact))
	_after.tooltip_text = OrderDraft.after_contact_help(draft.after_contact, state.rules)
	var missing := draft.missing(frame)
	_summary.text = "\n".join(_summary_lines())
	_summary.visible = _summary.text != ""
	_send.disabled = missing != ""
	_hint.text = _hint_text(missing)
	_hint.visible = _hint.text != ""
	# What came of the last order, or else what to do with this one.
	var tip := "Enter sends it too."
	if draft.moves():
		tip += " Shift + right-click adds a place to pass."
	var answer: Dictionary = _answers.get(draft.unit, {"text": "" if missing != "" else tip, "colour": Look.DIM})
	_status.text = answer.text
	_status.add_theme_color_override("font_color", answer.colour)
	_ask_about(_what_to_ask())


## Whether what becomes of a move after a contact counts for the order: it
## moves the unit, or gives new instructions to one that has somewhere to
## go already.
func _may_go_on() -> bool:
	if not state.takes.has("after_contact") or not draft.can_go_on():
		return false
	return draft.moves() or Describe.goes_somewhere(state.unit(draft.unit))


## The order as far as what it would do depends on it: not its purpose, or
## what the unit does on contact, except where it would withdraw to. Empty
## when there is nothing to ask, or nobody to ask it.
func _what_to_ask() -> Dictionary:
	if not state.takes.has("preview") or not _taking_orders() or draft.missing(frame) != "":
		return {}
	var order := draft.to_order(frame)
	var instruction: Dictionary = order.get("on_contact", {})
	for part: String in ["purpose", "on_contact", "after_contact"]:
		order.erase(part)
	if instruction.has("withdraw_to"):
		order["on_contact"] = {"response": "withdraw", "withdraw_to": instruction.withdraw_to}
	return order


## Turns to a question: one other than the last makes the panel let go of
## what it knew, and ask soon.
func _ask_about(question: Dictionary) -> void:
	if question == _question:
		return
	_question = question
	preview = {}
	_no_preview = ""
	_asked = 0
	_ask_in = INF if question.is_empty() else ASK_AFTER_CHANGE
	_write_preview()


## Writes what the order would do. The lines keep their height while the
## panel waits for an answer, so that it doesn't jump at every change.
func _write_preview() -> void:
	_since_words = 0.0
	var said: Array[Array] = []
	if not preview.is_empty():
		said = PreviewWords.lines(state, draft, preview, state.now(Time.get_ticks_msec()))
	elif _no_preview != "":
		said = [["No preview: %s." % _no_preview, Look.DIM]]
	elif not _question.is_empty():
		said = [["Working out what it would do…", Look.DIM]]
	var waits := preview.is_empty() and _no_preview == "" and not _question.is_empty()
	_preview_lines.custom_minimum_size.y = _preview_lines.size.y if waits else 0.0
	_preview_lines.visible = not said.is_empty()
	while _preview_lines.get_child_count() < said.size():
		_preview_lines.add_child(Look.paragraph("", Look.SMALL))
	for i in _preview_lines.get_child_count():
		var line: Label = _preview_lines.get_child(i)
		line.visible = i < said.size()
		if line.visible:
			line.text = Look.unbroken(str(said[i][0]))
			line.add_theme_color_override("font_color", said[i][1])


## Where the order sends the unit, once the player has said, and what
## becomes of the order it has. The rest of the order the controls show.
func _summary_lines() -> PackedStringArray:
	var lines := PackedStringArray()
	if draft.moves() and draft.missing(frame) == "":
		lines.append(draft.describe(frame)[0])
	if draft.action == "":
		return lines
	var own := state.unit(draft.unit)
	var goes_on := draft.action == "instruct"
	var waiting: Dictionary = own.get("waiting", {})
	if not waiting.is_empty():
		lines.append(("Its order to %s still waits." if goes_on else "This replaces its order to %s, which waits.") % Describe.task(waiting))
	var route: Dictionary = own.get("route", {})
	if not route.is_empty():
		var to := str((route.get("to", {}) as Dictionary).get("grid", ""))
		if Describe.falls_back(own):
			lines.append("It is falling back to %s, and gets there first." % to)
		else:
			lines.append(("It goes on to %s." if goes_on else "This replaces its move to %s.") % to)
	return lines


## What the order still needs, or what comes of it, or empty when the
## rest of the panel says all of that.
func _hint_text(missing: String) -> String:
	if picking_withdraw:
		return "Click the map where it withdraws to. Esc stops."
	if draft.action == "move" and not draft.has_to:
		return OrderDraft.ACTION_HELP.move
	if missing != "":
		return missing
	if state.unit(draft.unit).has("contact"):
		match draft.action:
			"instruct":
				return "It goes on as it is. Its instructions count from the next exchange."
			"hold":
				return "In contact, it stands where it is now, and its instruction counts from the next exchange."
		return "In contact, this waits until the contact is over. Its instruction counts from the next exchange."
	return "" if draft.action == "move" else OrderDraft.action_help(draft.action, state.rules)


## Says what each order means, and each choice for a move after a contact,
## with the numbers of the world's rules.
func _write_help() -> void:
	for action: String in _actions:
		(_actions[action] as Button).tooltip_text = OrderDraft.action_help(action, state.rules)
	for i in OrderDraft.AFTER_CONTACT.size():
		_after.set_item_tooltip(i, OrderDraft.after_contact_help(OrderDraft.AFTER_CONTACT[i], state.rules))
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


func _on_after_contact(index: int) -> void:
	draft.after_contact = OrderDraft.AFTER_CONTACT[index]
	_fill()


func _on_pick() -> void:
	picking_withdraw = true
	_fill()


func _on_clear_withdraw() -> void:
	draft.clear_withdraw_to()
	_fill()


func _process(delta: float) -> void:
	if not visible or draft == null:
		return
	_ask_in -= delta
	if _ask_in <= 0.0:
		_ask()
	_since_words += delta
	if _since_words >= WORDS_EVERY and not preview.is_empty():
		_write_preview()


## Asks what the order would do.
func _ask() -> void:
	_ask_in = ASK_EVERY_MOVING if state.unit(draft.unit).has("route") else ASK_EVERY
	preview_requested.emit(_question)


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


## Gives the fields the height they need, or what is left of the most the
## panel may take.
func _fit_fields() -> void:
	var rest := get_combined_minimum_size().y - _scroll.custom_minimum_size.y
	_scroll.custom_minimum_size.y = minf(_fields.get_combined_minimum_size().y, maxf(_most - rest, LEAST_FIELDS))


func _column() -> VBoxContainer:
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 6)
	return column


## A row for a field, after the others, with its name.
func _row(title: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(_label(title))
	_fields.add_child(row)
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
