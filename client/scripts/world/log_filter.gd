# SPDX-License-Identifier: AGPL-3.0-or-later
## Picks the entries of the side's log that the player wants to read: all
## of them, or those about one unit, the contacts, the objectives, orders
## and moves, or what the side sees of the enemy.
##
## It takes the entries in the log's order, since it follows which
## contacts the unit is in to pick the exchanges it fights: those name no
## unit.
class_name LogFilter
extends RefCounted

## The choices, in the order the panel offers them, and the name of each.
## [constant UNIT] is the unit the player picked.
const ALL := "all"
const UNIT := "unit"
const CONTACTS := "contacts"
const OBJECTIVES := "objectives"
const ORDERS := "orders"
const SIGHTINGS := "sightings"
const NAMES := {
	ALL: "All",
	UNIT: "Unit",
	CONTACTS: "Contacts",
	OBJECTIVES: "Objectives",
	ORDERS: "Orders",
	SIGHTINGS: "Sightings",
}
## What each choice shows, for the player.
const TIPS := {
	ALL: "Everything your side has to say.",
	UNIT: "What names the unit you picked, and the exchanges it fights.",
	CONTACTS: "Contacts: who is in them, each exchange, and what came of it.",
	OBJECTIVES: "Objectives taken, lost and contested, and the day's result.",
	ORDERS: "Your orders and what came of them: moves, arrivals and recovery.",
	SIGHTINGS: "What your side sees of the enemy.",
}

## Which events each choice shows. An event that is in none, such as a
## change of the weather, shows only with all.
const EVENTS := {
	CONTACTS: [
		"contact_report", "contact_left", "response_chosen", "exchange_rolled", "exchange_waits",
		"consequence", "falling_back", "disengaged",
	],
	OBJECTIVES: ["objectives_held", "objective_changed", "day_result", "secondary_conditions"],
	ORDERS: [
		"move_ordered", "hold_ordered", "observe_ordered", "reorganize_ordered", "instructed", "already_there",
		"order_waits", "order_returned", "order_resumed", "order_closed", "falling_back", "crossed",
		"arrived", "entered_map", "left_map", "readiness_recovered", "strength_recovered",
		"reorganize_finished", "still_moving",
	],
	SIGHTINGS: ["report", "out_of_view"],
}

## One of the choices above.
var choice := ALL
## The unit whose entries [constant UNIT] shows.
var unit := ""
## The contacts the unit is in, by number, as far as the log has said.
var _contacts := {}


func _init(chosen := ALL, about := "") -> void:
	choice = chosen
	unit = about


## Whether to show an entry: the next in the log.
func takes(entry: Dictionary) -> bool:
	if choice == ALL:
		return true
	var event: Dictionary = entry.get("event", {})
	if choice == UNIT:
		return unit != "" and _about_unit(entry, event)
	return str(event.get("type", "")) in EVENTS.get(choice, [])


## Whether an entry is about the unit: it names it, or it is an exchange
## of a contact the unit is in, or that contact's end.
func _about_unit(entry: Dictionary, event: Dictionary) -> bool:
	var names_it := names(str(entry.get("text", "")), unit) or names(str(entry.get("plain", "")), unit)
	var contact := int(event.get("contact", 0))
	if contact == 0:
		return names_it
	match str(event.get("type", "")):
		"contact_left":
			if names_it:
				_contacts.erase(contact)
			return names_it
		"disengaged":
			return _contacts.erase(contact)
	if names_it:
		_contacts[contact] = true
	return names_it or (_contacts.has(contact) and event.get("type", "") in ["exchange_rolled", "exchange_waits"])


## Whether a text names a unit: `N1` is in `N1's order N1-2`, and not in
## `N12 holds`.
static func names(text: String, id: String) -> bool:
	var at := text.find(id)
	while at >= 0:
		var end := at + id.length()
		var clear_before := at == 0 or not _joins(text[at - 1])
		var clear_after := end >= text.length() or not _joins(text[end])
		if clear_before and clear_after:
			return true
		at = text.find(id, at + 1)
	return false


## Whether a character would make an id beside it part of a longer word.
static func _joins(character: String) -> bool:
	return character.is_valid_int() or character.to_lower() != character.to_upper()
