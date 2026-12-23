# SPDX-License-Identifier: AGPL-3.0-or-later
## Optional playtest feedback. The game keeps running behind the form.
## No network request is made until the player presses Send.
class_name FeedbackPanel
extends ColorRect

signal marks_changed(count: int)
signal status_changed(text: String)

const ENDPOINT := "https://olive-drab-playtest.steelyquail256.chatgpt.site/v1/reports"
const LABELS := ["Result only", "Bug", "Confusing", "Balance", "Idea", "Felt good"]
const IMPACTS := ["Kept playing", "Needed a workaround", "Couldn't continue"]
const FREQUENCY := ["Seen once", "Sometimes", "Every time"]

var _world: WorldState
var _solo := false
var _path := ""
var _marks: Array[Dictionary] = []
var _data := {}
var _current := {}
var _result_id := ""
var _shared := false
var _sending := false
var _kind := ""
var _retry := {}
var _id := ""
var _tabs: Array[Button] = []
var _title := Look.heading("Playtest feedback", 24)
var _help := Look.paragraph("", Look.SMALL, Look.DIM)
var _steps := TextEdit.new()
var _note := TextEdit.new()
var _expected := TextEdit.new()
var _impact := OptionButton.new()
var _repeat := OptionButton.new()
var _include := CheckBox.new()
var _info := Look.paragraph("", Look.SMALL, Look.DIM)
var _status := Look.paragraph("", Look.SMALL)
var _send := Look.button("Send report")
var _scroll := ScrollContainer.new()
var _http := HTTPRequest.new()
var _closed := Look.button("Close")


func _ready() -> void:
	hide()
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	color = Color(0.02, 0.03, 0.02, 0.64)
	theme = Look.theme()
	var centre := CenterContainer.new()
	add_child(centre)
	centre.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	var card := PanelContainer.new()
	card.custom_minimum_size.x = 680
	var box := Look.card(Look.HEADING)
	box.set_content_margin_all(18)
	card.add_theme_stylebox_override("panel", box)
	centre.add_child(card)
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 10)
	card.add_child(column)
	var top := HBoxContainer.new()
	column.add_child(top)
	_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top.add_child(_title)
	_closed.focus_mode = Control.FOCUS_ALL
	_closed.pressed.connect(hide)
	top.add_child(_closed)
	column.add_child(_help)
	var choices := HBoxContainer.new()
	column.add_child(choices)
	for i in LABELS.size():
		var button := Look.button(LABELS[i])
		button.focus_mode = Control.FOCUS_ALL
		button.toggle_mode = true
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.pressed.connect(_choose.bind(PlaytestReport.KINDS[i]))
		choices.add_child(button)
		_tabs.append(button)
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	_scroll.follow_focus = true
	get_viewport().size_changed.connect(_fit)
	column.add_child(_scroll)
	var body := VBoxContainer.new()
	body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.add_theme_constant_override("separation", 7)
	_scroll.add_child(body)
	_field(body, _steps, "What did you do?", "Give us the steps to repeat it. Mention the unit or button you used.")
	_field(body, _note, "What happened?", "What did you see, and how did it affect play?")
	_field(body, _expected, "What did you expect?", "What should have happened instead?")
	var impact_row := HBoxContainer.new()
	body.add_child(impact_row)
	impact_row.add_child(Look.label("Impact"))
	_pick(impact_row, _impact, IMPACTS)
	impact_row.add_child(Look.label("How often?"))
	_pick(impact_row, _repeat, FREQUENCY)
	_include.toggled.connect(func(_on: bool) -> void: _refresh())
	body.add_child(_include)
	body.add_child(_info)
	column.add_child(Look.paragraph("Private to the POD team on GitHub. Leave names and personal details out. No raw logs, saves, server addresses or credentials are attached.", Look.SMALL, Look.DIM))
	_status.custom_minimum_size.y = 22
	column.add_child(_status)
	var buttons := HBoxContainer.new()
	column.add_child(buttons)
	var copy := Look.button("Copy report")
	copy.focus_mode = Control.FOCUS_ALL
	copy.pressed.connect(_copy)
	buttons.add_child(copy)
	Look.make_main(_send)
	_send.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_send.focus_mode = Control.FOCUS_ALL
	_send.pressed.connect(_submit)
	buttons.add_child(_send)
	add_child(_http)
	_http.timeout = 15.0
	_http.max_redirects = 0
	_http.body_size_limit = 4096
	_http.request_completed.connect(_answer)


func _field(body: Control, edit: TextEdit, title: String, hint: String) -> void:
	var group := VBoxContainer.new()
	group.add_child(Look.label(title))
	edit.placeholder_text = hint
	edit.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	edit.custom_minimum_size.y = 65
	edit.text_changed.connect(_refresh)
	group.add_child(edit)
	body.add_child(group)


func _pick(row: HBoxContainer, pick: OptionButton, items: Array) -> void:
	for item: String in items:
		pick.add_item(item)
	pick.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(pick)


## The key is local only. Keep marks and the random result receipt across
## closing the client, including a solo world that gets a new address.
func join(state: WorldState, solo: bool, path: String) -> void:
	reset()
	_world = state
	_solo = solo
	_path = path
	var file := ConfigFile.new()
	if _path != "" and file.load(_path) == OK:
		_result_id = str(file.get_value("local", "receipt", ""))
		_shared = bool(file.get_value("local", "shared", false))
		for item: Dictionary in file.get_value("local", "marks", []):
			if _marks.size() == PlaytestReport.MAX_MARKS:
				break
			_marks.append(PlaytestReport.mark(state, str(item.unit), int(item.at), int(item.seq)))
	if _result_id.length() != 32 or not _result_id.is_valid_hex_number(false):
		_result_id = _receipt()
	marks_changed.emit(_marks.size())


func _save() -> void:
	marks_changed.emit(_marks.size())
	if _path == "":
		return
	var file := ConfigFile.new()
	var refs := []
	for item in _marks:
		refs.append({"unit": item.get("unit", ""), "at": item.at, "seq": item.seq})
	file.set_value("local", "marks", refs)
	file.set_value("local", "receipt", _result_id)
	file.set_value("local", "shared", _shared)
	file.save(_path)


func reset() -> void:
	hide()
	_http.cancel_request()
	_world = null
	_marks.clear()
	_path = ""
	_result_id = ""
	_shared = false
	_retry = {}
	_id = ""
	_kind = ""
	_data = {}
	_current = {}
	_busy(false)
	_clear()


func _clear() -> void:
	for edit: TextEdit in [_steps, _note, _expected]:
		edit.text = ""
	_impact.select(0)
	_repeat.select(0)
	_include.set_pressed_no_signal(true)


func mark(selected: String) -> bool:
	if _world == null or _sending or _world.ended():
		return false
	var saved := PlaytestReport.mark(_world, selected)
	if not _marks.is_empty() and _marks.back() == saved:
		return true
	if _marks.size() == PlaytestReport.MAX_MARKS:
		_marks.pop_front()
	_marks.append(saved)
	_include.set_pressed_no_signal(true)
	_save()
	return true


func open(selected := "", share_result := false) -> void:
	if _world == null:
		return
	if not _sending:
		_data = PlaytestReport.capture(_world, _solo)
		_current = PlaytestReport.mark(_world, selected)
		_status.text = ""
		_scroll.scroll_vertical = 0
		var finished := _data.has("result")
		_title.text = "How did it play?" if finished else "Playtest feedback"
		_help.text = "Send the result alone, or choose a topic to tell us more." if finished else "The clock keeps running. Press F8 during play to mark a moment for later."
		_tabs[0].visible = finished
		var chosen := _kind
		if chosen == "" or (chosen == "result" and not finished) or (finished and share_result):
			chosen = "result" if finished else "bug"
		_choose(chosen)
	show()
	_closed.grab_focus()


func _choose(kind: String) -> void:
	_kind = kind
	var finding := kind in PlaytestReport.FINDINGS
	for i in _tabs.size():
		_tabs[i].set_pressed_no_signal(PlaytestReport.KINDS[i] == kind)
	_steps.get_parent().visible = finding
	_expected.get_parent().visible = finding
	_impact.get_parent().visible = finding
	_note.get_parent().visible = kind != "result"
	var label := _note.get_parent().get_child(0) as Label
	label.text = "What happened?"
	_note.placeholder_text = "What did you see, and how did it affect play?"
	if kind == "idea":
		label.text = "What would you change?"
		_note.placeholder_text = "Tell us your idea."
	elif kind == "good":
		label.text = "What worked well?"
		_note.placeholder_text = "What should we keep?"
	elif kind == "confusing":
		label.text = "What was confusing?"
	elif kind == "balance":
		label.text = "What felt out of balance?"
	_include.visible = kind != "result" and (finding or not _marks.is_empty())
	_include.text = "Include recent unit actions and log references" if _marks.is_empty() else "Include marked moments (%d) and recent unit actions" % _marks.size()
	_fit()
	_scroll.scroll_vertical = 0
	_refresh()


## Keep all three questions and the player's choice about including
## actions in view at 720p. A taller window can show the details too.
func _fit() -> void:
	var room := get_viewport().get_visible_rect().size.y - 300.0
	var wanted := 540.0 if _kind in PlaytestReport.FINDINGS else 240.0 if _kind != "result" else 84.0
	_scroll.custom_minimum_size.y = clampf(room, 80.0, wanted)


## Only what the player controls. A later clock, a new selection or the
## end of the day must not change an unconfirmed report on a retry.
func _answers() -> Dictionary:
	var data := {"kind": _kind}
	if _kind != "result":
		data.note = _note.text.strip_edges()
		if _include.button_pressed and _include.visible:
			data.marks = _marks.duplicate(true)
	if _kind in PlaytestReport.FINDINGS:
		data.steps = _steps.text.strip_edges()
		data.expected = _expected.text.strip_edges()
		data.impact = _impact.selected
		data.frequency = _repeat.selected
	return data


func _payload() -> Dictionary:
	var answers := _answers()
	if answers == _retry.get("answers", {}):
		return _retry.payload.duplicate(true)
	if answers.has("marks") and answers.marks.is_empty():
		answers.marks = [_current]
	var data := _data.duplicate(true)
	data.merge(answers)
	return data


func _refresh() -> void:
	if _world == null or _data.is_empty():
		return
	var data := _payload()
	_info.text = PlaytestReport.describe(data)
	_send.text = "Send result" if _kind == "result" else "Send report"
	_send.disabled = _sending or (_kind == "result" and _shared)
	var why := PlaytestReport.problem(data)
	if _sending:
		_say("Sending…")
	elif _kind == "result" and _shared:
		_say("You already shared this result. You can still send feedback.")
	elif why != "":
		_send.disabled = true
		_say(why)
	elif not _retry.is_empty() and _answers() == _retry.answers:
		_send.text = "Retry report"
		_say("Delivery unconfirmed. Retry with the original details or edit your report.")
	else:
		_say("")


func _say(message: String, colour := Look.DIM) -> void:
	_status.text = message
	_status.add_theme_color_override("font_color", colour)


func _copy() -> void:
	var data := _payload()
	var lines := PackedStringArray([LABELS[PlaytestReport.KINDS.find(_kind)], PlaytestReport.describe(data)])
	if data.has("steps"):
		lines.append("Steps: %s\nObserved: %s\nExpected: %s\n%s · %s" % [
			data.steps, data.note, data.expected, IMPACTS[data.impact], FREQUENCY[data.frequency],
		])
	elif data.has("note"):
		lines.append(data.note)
	DisplayServer.clipboard_set("\n".join(lines))
	_say("Report copied. You can save it for later.")


func _receipt() -> String:
	return Crypto.new().generate_random_bytes(16).hex_encode()


## A result has its own receipt. Sharing it must leave a separate
## unconfirmed finding intact, including the exact moment it described.
func _submission() -> Dictionary:
	var data := _payload()
	if _kind == "result":
		_id = _result_id
	else:
		var answers := _answers()
		if answers != _retry.get("answers", {}):
			_retry = {"answers": answers, "payload": data.duplicate(true), "id": _receipt()}
		_id = _retry.id
	data.id = _id
	return data


func _submit() -> void:
	_refresh()
	if _send.disabled:
		return
	var data := _submission()
	_save()
	_busy(true)
	var headers := PackedStringArray(["Content-Type: application/json"])
	var error := _http.request(ENDPOINT, headers, HTTPClient.METHOD_POST, JSON.stringify(data))
	if error != OK:
		_failed(0)


func _busy(waiting: bool) -> void:
	_sending = waiting
	for button in _tabs:
		button.disabled = waiting
	for edit: TextEdit in [_steps, _note, _expected]:
		edit.editable = not waiting
	_include.disabled = waiting
	_impact.disabled = waiting
	_repeat.disabled = waiting
	_refresh()


func _answer(result: int, code: int, _headers: PackedStringArray, body: PackedByteArray) -> void:
	var response := JSON.new()
	if result != HTTPRequest.RESULT_SUCCESS or code != 202 or response.parse(body.get_string_from_utf8()) != OK:
		_failed(code)
		return
	if not response.data is Dictionary or response.data.get("received") != _id:
		_failed(code)
		return
	if _kind == "result":
		_shared = true
	else:
		_retry = {}
		if _include.button_pressed:
			_marks.clear()
	_save()
	_busy(false)
	if _kind != "result":
		_clear()
	_choose("result" if _data.has("result") else "bug")
	_say("Thank you. Your report is queued for the team (%s)." % _id.left(8), Look.GOOD)
	if not visible:
		status_changed.emit("Feedback received (%s)." % _id.left(8))


func _failed(code: int) -> void:
	_busy(false)
	var reason := "Couldn’t confirm delivery. Retry or copy the report."
	if code == 429:
		reason = "Too many reports just now. Try later or copy this report."
	elif code == 400 or code == 413:
		reason = "Remove addresses, codes or links and try again. You can also copy the report."
	_say(reason, Look.ERROR)
	if not visible:
		status_changed.emit("Open Feedback to retry your report.")
