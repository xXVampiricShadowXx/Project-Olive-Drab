# SPDX-License-Identifier: AGPL-3.0-or-later
## What the player should not miss, picked from the side's log as it
## comes: an order of theirs that came back, and an objective that changed
## hands or is contested. A contact in which their units wait for an
## instruction calls for their attention too; its card
## ([SituationList]) says the rest.
##
## The alerts only point at what the log and the side's view already
## say. A returned order's alert lasts until its unit takes another order,
## and an objective's until the next change to it. The player can put any
## alert away.
class_name Alerts
extends RefCounted

## The alerts on show, oldest first. Each has a `key`, its `kind`
## (`returned` or `objective`), and what to show for it: a `unit` to
## pick, or a `place`, `{x, y}` in metres.
##
## A returned order's alert has the `order`, its `unit` and the `reason`;
## an objective's alert has the `objective`, its place in the world's
## list as `index`, and its `holder`, `contested` and `taken_from`.
var items: Array[Dictionary] = []


## Takes in log entries. `live` is true for entries that came while the
## player was seated, or while the client was taking the seat again; the
## backlog a seat brings when it is first taken raises nothing. Gives
## back true when units of the seat's came into a contact without an
## instruction for it, which is worth the player's attention at once.
func take_entries(state: WorldState, entries: Array, live: bool) -> bool:
	if not live:
		return false
	var urgent := false
	for entry: Dictionary in entries:
		var event: Dictionary = entry.get("event", {})
		match str(event.get("type", "")):
			"contact_report":
				for id: Variant in event.get("awaiting", []):
					urgent = urgent or state.commands(str(id))
			"order_returned":
				if state.commands(str(event.get("unit", ""))):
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
				_take_objective(state, event)
	return urgent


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


## An alert's heading, such as `Order N1-2 came back`.
static func title(alert: Dictionary) -> String:
	match str(alert.get("kind", "")):
		"returned":
			return "Order %s came back" % alert.order
		"objective":
			if alert.get("taken_from", "") != "":
				return "Objective lost" if alert.get("lost", false) else "Objective taken"
			return "Objective contested"
	return ""


## What an alert says, in a sentence or two. An objective's says what the
## side's own units on it are doing now.
static func text(alert: Dictionary, state: WorldState) -> String:
	match str(alert.get("kind", "")):
		"returned":
			return "%s: %s." % [alert.unit, Describe.sentence(str(alert.reason))]
		"objective":
			var lines := PackedStringArray([str(alert.get("says", ""))])
			for line in Describe.standing(state, int(alert.get("index", -1))):
				lines.append("%s." % line)
			return " ".join(lines)
	return ""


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
		says = ("Your side still holds %s, but enemy units are on it too." if holder == own else "Your units are on %s, but the enemy still holds it.") % what
	else:
		# The contest is over and nothing changed hands.
		dismiss(key)
		return
	var index := -1
	for i in state.objectives.size():
		if str((state.objectives[i] as Dictionary).get("name", "")) == name:
			index = i
	_put(
		{
			"key": key,
			"kind": "objective",
			"objective": name,
			"index": index,
			"holder": holder,
			"contested": event.get("contested", false),
			"taken_from": taken_from,
			"lost": taken_from == own,
			"says": says,
			"place": (state.objectives[index] as Dictionary).get("at", {}) if index >= 0 else {},
		}
	)


## Puts an alert in, in place of one with the same key, as the newest.
func _put(alert: Dictionary) -> void:
	dismiss(str(alert.key))
	items.append(alert)
