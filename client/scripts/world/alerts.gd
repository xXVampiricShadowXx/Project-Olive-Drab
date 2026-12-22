# SPDX-License-Identifier: AGPL-3.0-or-later
## What the player should not miss, picked from the side's log as it
## comes: a contact in which their units wait for an instruction, an
## order of theirs that came back, and an objective that changed hands or
## is contested.
##
## The alerts only point at what the log and the side's view already
## say. A contact's alert lasts while any of its units still has no
## instruction for it, a returned order's until its unit takes another
## order, and an objective's until the next change to it. The player can
## put any alert away.
class_name Alerts
extends RefCounted

## The alerts on show, oldest first. Each has a `key`, its `kind`
## (`contact`, `returned` or `objective`), and what to show for it: a
## `unit` to pick, or a `place`, `{x, y}` in metres.
##
## A contact's alert has its `contact` number, the `units` still waiting
## for an instruction, the `deadline` its last report gave, in world
## seconds, and `defaulted`, the units that have since fought an exchange
## on the default response. A returned order's alert has the `order`, its
## `unit` and the `reason`; an objective's alert has the `objective` and
## its `holder`, `contested` and `taken_from`.
var items: Array[Dictionary] = []


## Takes in log entries. `live` is true for entries that came while the
## player was seated, or while the client was taking the seat again; the
## backlog a seat brings when it is first taken only raises contacts
## that still wait. Gives back true when a contact alert came or grew,
## which is worth the player's attention at once.
func take_entries(state: WorldState, entries: Array, live: bool) -> bool:
	var urgent := false
	for entry: Dictionary in entries:
		var event: Dictionary = entry.get("event", {})
		match str(event.get("type", "")):
			"contact_report":
				urgent = _take_report(state, event) or urgent
			"response_chosen":
				_take_response(event)
			"order_returned":
				if live and state.commands(str(event.get("unit", ""))):
					_put(
						{
							"key": "returned:%s" % event.get("order", ""),
							"kind": "returned",
							"order": str(event.get("order", "")),
							"unit": str(event.get("unit", "")),
							"reason": str(event.get("reason", "")),
						}
					)
			"objective_changed":
				if live:
					_take_objective(state, event)
	refresh(state)
	return urgent and live


## Drops what the side's view shows is over: a contact's units that have
## an instruction now, have left the contact or the map, and a contact's
## alert once none of its units is left waiting.
func refresh(state: WorldState) -> void:
	var kept: Array[Dictionary] = []
	for alert: Dictionary in items:
		if alert.kind == "contact":
			var waiting: Array[String] = []
			for id: String in alert.units:
				if _still_waits(state, id, int(alert.contact)):
					waiting.append(id)
			alert.units = waiting
			if waiting.is_empty():
				continue
			alert.unit = waiting[0]
		kept.append(alert)
	items = kept


## The player gave a unit an order the server took: what came back of its
## earlier orders is behind it.
func order_taken(unit: String) -> void:
	items = items.filter(func(alert: Dictionary) -> bool: return not (alert.kind == "returned" and alert.unit == unit))


## The player has seen an alert and put it away.
func dismiss(key: String) -> void:
	items = items.filter(func(alert: Dictionary) -> bool: return alert.key != key)


## The alert with this key, or an empty dictionary.
func find(key: String) -> Dictionary:
	for alert: Dictionary in items:
		if alert.key == key:
			return alert
	return {}


## An alert's heading, such as `Contact 3`.
static func title(alert: Dictionary) -> String:
	match str(alert.get("kind", "")):
		"contact":
			return "Contact %d" % int(alert.contact)
		"returned":
			return "Order %s came back" % alert.order
		"objective":
			if alert.get("taken_from", "") != "":
				return "Objective lost" if alert.get("lost", false) else "Objective taken"
			return "Objective contested"
	return ""


## What an alert says at the world's time `now`, in a sentence or two.
static func text(alert: Dictionary, state: WorldState, now: float) -> String:
	match str(alert.get("kind", "")):
		"contact":
			var waiting: Array[String] = []
			var fought: Array[String] = []
			for id: String in alert.units:
				if (alert.defaulted as Array).has(id):
					fought.append(id)
				else:
					waiting.append(id)
			var parts := PackedStringArray()
			if not waiting.is_empty():
				var verb := "needs" if waiting.size() == 1 else "need"
				var deadline: float = alert.deadline
				parts.append(
					"%s %s an instruction by %s, %s."
					% [listed(waiting), verb, WorldState.clock_text(deadline, now), state.until_text(deadline, now)]
				)
			if not fought.is_empty():
				var verbs := ["has", "fights"] if fought.size() == 1 else ["have", "fight"]
				parts.append("%s %s no instruction, and %s on the default response." % [listed(fought), verbs[0], verbs[1]])
			return " ".join(parts)
		"returned":
			return "%s: %s." % [alert.unit, Describe.sentence(str(alert.reason))]
		"objective":
			return str(alert.get("says", ""))
	return ""


## Ids listed as people write them: `N1`, `N1 and N2`, `N1, N2 and N3`.
static func listed(ids: Array[String]) -> String:
	if ids.size() <= 1:
		return "".join(ids)
	return "%s and %s" % [", ".join(ids.slice(0, ids.size() - 1)), ids[ids.size() - 1]]


func _take_report(state: WorldState, event: Dictionary) -> bool:
	var contact := int(event.get("contact", 0))
	var waiting: Array[String] = []
	for id: Variant in event.get("awaiting", []):
		if state.commands(str(id)):
			waiting.append(str(id))
	if waiting.is_empty():
		return false
	_put(
		{
			"key": "contact:%d" % contact,
			"kind": "contact",
			"contact": contact,
			"units": waiting,
			"deadline": WorldState.read_time(str(event.get("next_exchange", ""))),
			"defaulted": [],
			"unit": waiting[0],
		}
	)
	return true


## An exchange came while a unit had no instruction: it fought on the
## default response.
func _take_response(event: Dictionary) -> void:
	var alert := find("contact:%d" % int(event.get("contact", 0)))
	var id := str(event.get("unit", ""))
	if not alert.is_empty() and (alert.units as Array).has(id) and not (alert.defaulted as Array).has(id):
		alert.defaulted.append(id)


func _take_objective(state: WorldState, event: Dictionary) -> void:
	var name := str(event.get("objective", ""))
	var key := "objective:%s" % name
	var own := state.side_id()
	var holder := str(event.get("holder", ""))
	var from: Variant = event.get("taken_from")
	var taken_from := str(from) if from != null else ""
	var what := "%s (%s, %s)" % [name, Describe.words(str(event.get("kind", ""))), event.get("tier", "")]
	var says := ""
	if taken_from != "":
		says = ("The enemy took %s." if taken_from == own else "Your side took %s.") % what
	elif event.get("contested", false):
		says = (
			("Enemy units stand on %s, which your side still holds." if holder == own else "Your units stand on %s, which the enemy still holds.")
			% what
		)
	else:
		# The contest is over and nothing changed hands.
		dismiss(key)
		return
	var place := {}
	for objective: Dictionary in state.objectives:
		if str(objective.get("name", "")) == name:
			place = objective.get("at", {})
	_put(
		{
			"key": key,
			"kind": "objective",
			"objective": name,
			"holder": holder,
			"contested": event.get("contested", false),
			"taken_from": taken_from,
			"lost": taken_from == own,
			"says": says,
			"place": place,
		}
	)


## Puts an alert in, in place of one with the same key, as the newest.
func _put(alert: Dictionary) -> void:
	dismiss(str(alert.key))
	items.append(alert)


static func _still_waits(state: WorldState, id: String, contact: int) -> bool:
	var own := state.unit(id)
	return (
		str(own.get("status", "")) == "on_map"
		and own.has("contact")
		and int(own.contact) == contact
		and (own.get("on_contact", {}) as Dictionary).is_empty()
	)
