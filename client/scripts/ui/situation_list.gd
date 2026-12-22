# SPDX-License-Identifier: AGPL-3.0-or-later
## What is going on, down the left of the map: a card for each contact
## the side's units are in, and the alerts. Contacts in which a unit waits
## for an instruction come first, the soonest exchange at the top; then
## the alerts, about orders before those about objectives; then the other
## contacts. While the guide ([GuideCard]) is open, it is over them all. The
## list scrolls once there is more than the screen has room for.
class_name SituationList
extends ScrollContainer

## The player asked to see a contact on the map.
signal contact_shown(number: int)
## The player picked a unit in a contact.
signal unit_picked(id: String)
## The player asked to see what an alert is about.
signal alert_shown(alert: Dictionary)
## The player put an alert away.
signal alert_dismissed(key: String)

## How wide it is: its cards, and room for a scroll bar beside them.
const WIDTH := 370.0 + Look.SCROLL_BAR
## The narrowest it goes to stay clear of the orders panel.
const LEAST_WIDTH := 280.0
## The most alerts on show at once; the rest wait their turn.
const MOST_ALERTS := 4
## Which kinds of alert come first.
const FIRST := {"returned": 0, "stopped": 1, "objective": 2}
## How often everything is written again, in seconds, since the time left
## to an exchange runs down and reports get older.
const WORDS_EVERY := 0.25

## The guide, for the main screen to open.
var guide: GuideCard

var _state: WorldState
var _rows: VBoxContainer
## The card of each contact, by its number, and the row of each alert, by
## its key. They stay as long as what they show does, so that a button is
## not taken from under the pointer, and a folded card stays folded.
var _cards := {}
var _alert_rows := {}
var _more: PanelContainer
var _more_text: Label
## The part of the screen the list may take.
var _room := Rect2()
var _since_words := 0.0


func _ready() -> void:
	theme = Look.theme()
	horizontal_scroll_mode = SCROLL_MODE_DISABLED
	vertical_scroll_mode = SCROLL_MODE_RESERVE
	_rows = VBoxContainer.new()
	_rows.size_flags_horizontal = SIZE_EXPAND_FILL
	_rows.add_theme_constant_override("separation", 6)
	_rows.minimum_size_changed.connect(_fit)
	add_child(_rows)
	guide = GuideCard.new()
	_more = PanelContainer.new()
	_more.add_theme_stylebox_override("panel", Look.panel(6.0))
	_more_text = Look.label("", Look.SMALL, Look.DIM)
	_more.add_child(_more_text)


func _exit_tree() -> void:
	for kept: Control in [guide, _more]:
		if kept.get_parent() == null:
			kept.queue_free()


## Shows a world's contacts and its alerts, given oldest first.
func show_situation(state: WorldState, alerts: Array[Dictionary]) -> void:
	_state = state
	var order: Array[Control] = []
	if guide.is_open():
		order.append(guide)
	var waiting: Array[Dictionary] = []
	var others: Array[Dictionary] = []
	for contact: Dictionary in state.contacts:
		if state.awaiting(int(contact.get("id", 0))).is_empty():
			others.append(contact)
		else:
			waiting.append(contact)
	for contact in _soonest_first(waiting):
		order.append(_card(int(contact.get("id", 0))))
	var on_show := _first_alerts(alerts)
	for alert in on_show:
		order.append(_alert_row(alert))
	if alerts.size() > on_show.size():
		_more_text.text = "and %d more: put some away to see them" % (alerts.size() - on_show.size())
		order.append(_more)
	for contact in _soonest_first(others):
		order.append(_card(int(contact.get("id", 0))))
	_arrange(order)
	for alert in on_show:
		(_alert_rows[alert.key] as AlertRow).alert = alert
	_write()


## Empties the list: the player left the world.
func clear() -> void:
	_state = null
	guide.put_away()
	_arrange([])


## Gives the list a part of the screen: it takes its left, no more than
## it needs.
func fit(room: Rect2) -> void:
	_room = room
	_fit()


## What the list shows from the top, for checks: `guide`, `contact:3` for
## a contact, and an alert's key.
func showing() -> Array[String]:
	var keys: Array[String] = []
	for row in _rows.get_children():
		if row == guide:
			keys.append("guide")
		elif row is ContactCard:
			keys.append("contact:%d" % (row as ContactCard).number)
		elif row is AlertRow:
			keys.append(str((row as AlertRow).alert.key))
	return keys


## A contact's card, or null, for checks.
func card(number: int) -> ContactCard:
	return _cards.get(number)


func _process(delta: float) -> void:
	_since_words += delta
	if _since_words >= WORDS_EVERY:
		_write()


## Writes what everything on show says now.
func _write() -> void:
	_since_words = 0.0
	if _state == null:
		return
	var now := _state.now(Time.get_ticks_msec())
	for number: int in _cards:
		(_cards[number] as ContactCard).write(_state, now)
	for key: String in _alert_rows:
		var row: AlertRow = _alert_rows[key]
		row.write(_state, row.alert, now)


func _soonest_first(contacts: Array[Dictionary]) -> Array[Dictionary]:
	var sorted := contacts.duplicate()
	sorted.sort_custom(
		func(a: Dictionary, b: Dictionary) -> bool:
			var next_a := float(a.get("next_exchange", INF))
			var next_b := float(b.get("next_exchange", INF))
			return next_a < next_b if next_a != next_b else int(a.id) < int(b.id)
	)
	return sorted


## The alerts on show: orders that came back, units that wait for orders,
## then objectives, each the newest first.
func _first_alerts(alerts: Array[Dictionary]) -> Array[Dictionary]:
	var places: Array[int] = []
	for i in alerts.size():
		places.append(i)
	places.sort_custom(
		func(a: int, b: int) -> bool:
			var first_a: int = FIRST.get(alerts[a].get("kind", ""), FIRST.size())
			var first_b: int = FIRST.get(alerts[b].get("kind", ""), FIRST.size())
			return first_a < first_b if first_a != first_b else a > b
	)
	var out: Array[Dictionary] = []
	for i in places.slice(0, MOST_ALERTS):
		out.append(alerts[i])
	return out


func _card(number: int) -> ContactCard:
	if not _cards.has(number):
		var made := ContactCard.new(number)
		made.shown.connect(contact_shown.emit)
		made.unit_picked.connect(unit_picked.emit)
		_cards[number] = made
	return _cards[number]


func _alert_row(alert: Dictionary) -> AlertRow:
	var key := str(alert.key)
	if not _alert_rows.has(key):
		var made := AlertRow.new()
		made.alert = alert
		made.shown.connect(alert_shown.emit)
		made.dismissed.connect(alert_dismissed.emit)
		_alert_rows[key] = made
	return _alert_rows[key]


## Puts the rows in order, and lets go of those that are over.
func _arrange(order: Array[Control]) -> void:
	for child: Control in _rows.get_children():
		if not order.has(child):
			_rows.remove_child(child)
			if child != _more and child != guide:
				child.queue_free()
	for number: int in _cards.keys():
		if not order.has(_cards[number]):
			_cards.erase(number)
	for key: String in _alert_rows.keys():
		if not order.has(_alert_rows[key]):
			_alert_rows.erase(key)
	for i in order.size():
		if order[i].get_parent() == null:
			_rows.add_child(order[i])
		if order[i].get_index() != i:
			_rows.move_child(order[i], i)


func _fit() -> void:
	position = _room.position
	size = Vector2(minf(WIDTH, _room.size.x), minf(_rows.get_combined_minimum_size().y, _room.size.y))
