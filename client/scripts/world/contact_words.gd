# SPDX-License-Identifier: AGPL-3.0-or-later
## What the side knows of a contact its units are in, in words for the
## player: when its next exchange comes, each unit's instruction for it,
## what is known of the enemy in it, what the last exchange did, and why a
## unit near it is not in it.
class_name ContactWords
extends RefCounted

## What a unit did in an exchange, by the response it was given.
const DID := {
	"hold": "held",
	"probe": "probed",
	"attack": "attacked",
	"prepare": "dug in",
	"reserve": "stayed in reserve",
	"commit": "was committed",
	"withdraw": "tried to withdraw",
}
## Why a unit near a contact is not in it, for one unit and for more.
const APART := {
	"broken": ["broken", "broken"],
	"unarmed": ["no weapons", "no weapons"],
	"out_of_reach": ["the enemy is out of its reach", "the enemy is out of their reach"],
	"unseen": ["doesn't see the enemy", "don't see the enemy"],
	"unsure": ["only suspects where the enemy is", "only suspect where the enemy is"],
}
## What brings a unit into a contact, for the player.
const JOINS := (
	"A unit joins a contact once it sees an enemy unit in it within reach of its weapons, once one sees it within reach of theirs, or once the two come right up to each other."
)


## When the contact's next exchange comes, or what it waits for.
static func next(state: WorldState, contact: Dictionary, t: float) -> String:
	if state.ended():
		return "It was still going on when the world ended"
	if not contact.has("next_exchange"):
		return "Next exchange once units are within reach of each other again"
	var at := float(contact.next_exchange)
	return "Next exchange %s, at %s" % [state.until_text(at, t), WorldState.clock_text(at, t)]


## The units of the seat's in a contact that have no instruction for it,
## in a few words, or empty when each has one.
static func needs(state: WorldState, contact: Dictionary) -> String:
	var waiting := state.awaiting(int(contact.get("id", 0)))
	if waiting.is_empty():
		return ""
	return "%s %s an instruction" % [Describe.listed(waiting), "needs" if waiting.size() == 1 else "need"]


## One of the side's units in a contact: how worn it is, and its
## instruction; or, without one, what it did last time.
static func unit(state: WorldState, contact: Dictionary, own: Dictionary) -> String:
	var id := str(own.get("id", ""))
	var worn := PackedStringArray()
	for word: String in [own.get("strength", "fresh"), own.get("readiness", "steady"), own.get("preparation", "unprepared")]:
		if word not in ["fresh", "steady", "unprepared"]:
			worn.append(word)
	var text := id if worn.is_empty() else "%s (%s)" % [id, ", ".join(worn)]
	var told := Describe.instruction(own.get("on_contact", {}))
	if told != "":
		return "%s: %s" % [text, told]
	text += " needs an instruction" if state.commands(id) and not state.ended() else " has no instruction"
	for fought: Dictionary in _last_units(contact):
		if str(fought.get("unit", "")) == id:
			return "%s; last time it %s" % [text, _did(fought)]
	return text


## An enemy unit in a contact, by its label: how old its report is, how
## far to trust it now, and where it puts the enemy, from the nearest of
## the side's units in the contact.
static func enemy(state: WorldState, contact: Dictionary, label: String, t: float) -> String:
	var report := state.enemy(label)
	var text := Describe.sentence(label)
	if report.is_empty():
		return text
	var age := Describe.report_age(report, t)
	if str(report.get("now", "none")) == "none":
		return "%s: %s, %s" % [text, age, Describe.trust(report)]
	text += ": %s" % (age if report.get("in_view", false) else "%s, now %s" % [age, Describe.trust(report)])
	var at := Vector2(float(report.get("x", 0)), float(report.get("y", 0)))
	var nearest := {}
	var from := Vector2.ZERO
	for own in state.units_in(int(contact.get("id", 0))):
		var place := state.place_of(own, t)
		if nearest.is_empty() or place.distance_to(at) < from.distance_to(at):
			nearest = own
			from = place
	if nearest.is_empty():
		return text
	return "%s, %s of %s" % [text, Describe.beside(report, from), nearest.get("id", "")]


## The last exchange, and which side had the edge in it, or empty before
## the first.
static func last(state: WorldState, contact: Dictionary, t: float) -> String:
	var exchange: Dictionary = contact.get("last", {})
	if exchange.is_empty():
		return ""
	var edge: Dictionary = exchange.get("edge", {})
	var had := "neither side had the edge"
	if not edge.is_empty():
		var who := "your side" if str(edge.get("side", "")) == state.side_id() else "the enemy"
		had = "%s had %s edge" % [who, "a clear" if edge.get("clear", false) else "a narrow"]
	return "Exchange %d, %s: %s" % [int(exchange.get("number", 0)), WorldState.clock_text(float(exchange.get("at", 0)), t), had]


## What each of the side's units did in the last exchange, and what came
## of it for the unit; and why it found nowhere to fall back to, if it
## didn't.
static func results(contact: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray()
	for fought: Dictionary in _last_units(contact):
		var line := "%s %s" % [fought.get("unit", ""), _fared(fought)]
		if fought.has("no_way_out"):
			line += ". %s" % Describe.sentence(str(fought.no_way_out))
		lines.append(line)
	return lines


## The dice of the last exchange, which both sides know.
static func dice(contact: Dictionary) -> String:
	var exchange: Dictionary = contact.get("last", {})
	if exchange.is_empty():
		return ""
	return "The dice: NATO %d, Russia %d." % [int(exchange.get("nato_roll", 0)), int(exchange.get("russia_roll", 0))]


## The side's units near a contact that are not in it, and why, or empty
## when there are none.
static func near(contact: Dictionary) -> String:
	var by_reason := {}
	for apart: Dictionary in contact.get("near", []):
		var why := str(apart.get("apart", ""))
		if not by_reason.has(why):
			by_reason[why] = [] as Array[String]
		(by_reason[why] as Array[String]).append(str(apart.get("unit", "")))
	if by_reason.is_empty():
		return ""
	var parts := PackedStringArray()
	for why: String in by_reason:
		var ids: Array[String] = by_reason[why]
		var said: Array = APART.get(why, ["not in it", "not in it"])
		parts.append("%s (%s)" % [Describe.listed(ids), said[0 if ids.size() == 1 else 1]])
	return "Near, not in it: %s" % ", ".join(parts)


static func _last_units(contact: Dictionary) -> Array:
	return (contact.get("last", {}) as Dictionary).get("units", [])


## What a unit did in an exchange, and what came of it, in the server's
## plain words; an older server only gives what came of it, a part at a
## time.
static func _fared(fought: Dictionary) -> String:
	if fought.has("plain"):
		return str(fought.plain)
	var effects := PackedStringArray()
	for effect: Variant in fought.get("effects", []):
		effects.append(str(effect).replace(": now ", ", now "))
	return "%s: %s" % [_did(fought), "; ".join(effects) if not effects.is_empty() else "nothing changed for it"]


static func _did(fought: Dictionary) -> String:
	var response := str(fought.get("response", ""))
	return DID.get(response, response)
