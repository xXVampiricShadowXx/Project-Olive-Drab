# SPDX-License-Identifier: AGPL-3.0-or-later
## What an order would do, in words for the player, from the server's
## preview of it (docs/reference/protocol.md): the way its unit would go
## and how long that takes, the enemy it would pass, what it would recover
## where it stands, the objectives it would stand on, and where it would
## fall back to.
class_name PreviewWords
extends RefCounted

## Why a unit couldn't take an objective, for the player.
const CANNOT_TAKE := {
	"holds_no_ground": "its kind can't take or hold objectives",
	"broken": "it is broken",
}
## How far a place must be from a unit not to be where it stands, in
## metres.
const ELSEWHERE_M := 50.0


## What a preview says, a line for each part of it, each with its colour:
## `draft` is the order it is a preview of, and `t` the world's time now.
static func lines(state: WorldState, draft: OrderDraft, preview: Dictionary, t: float) -> Array[Array]:
	var said: Array[Array] = []
	if preview.has("comes_back"):
		said.append(["This order would come back: %s." % preview.comes_back, Look.ERROR])
	var route: Dictionary = preview.get("route", {})
	if not route.is_empty():
		said.append([_journey(state, draft, preview, t), Look.TEXT])
		said.append([_way(route), Look.DIM])
		said.append([_passes(state, route), Look.CONTACT])
	elif preview.get("there", false):
		said.append(["It is there already.", Look.TEXT])
	if preview.has("short_by_m"):
		said.append(["It can get no nearer: it ends %s short." % Describe.distance(float(preview.short_by_m)), Look.CONTACT])
	said.append(_recovery(state, draft, preview, t))
	said.append(_objectives(state, preview))
	said.append(_fall_back(state, draft, preview, t))
	return said.filter(func(line: Array) -> bool: return line[0] != "")


## When the unit gets where the order sends it, in a few words for the
## map, or empty when it goes nowhere.
static func arrival(draft: OrderDraft, preview: Dictionary, t: float) -> String:
	if not preview.has("route"):
		return ""
	var takes := float((preview.route as Dictionary).get("takes_s", 0))
	var there := "off the map" if draft.action == "leave" else "there"
	match str(preview.get("starts", "")):
		"after_contact":
			return "%s %s after its contact" % [there, WorldState.span_text(takes)]
		"once_back":
			t = float(preview.get("starts_at", t))
	return "%s at %s" % [there, WorldState.clock_text(t + takes, t, false)]


## How long the way is, and when the unit gets there: by the clock if the
## server knows when it sets off.
static func _journey(state: WorldState, draft: OrderDraft, preview: Dictionary, t: float) -> String:
	var route: Dictionary = preview.route
	var takes := float(route.get("takes_s", 0))
	var length := Describe.distance(float(route.get("length_m", 0)))
	var there := "off the map" if draft.action == "leave" else "there"
	match str(preview.get("starts", "")):
		"after_contact":
			return "%s: %s %s after it sets off, once its contact is over." % [length, there, WorldState.span_text(takes)]
		"once_back":
			var sets_off := float(preview.get("starts_at", t))
			return "%s: %s. It sets off at %s, once it has fallen back." % [length, arrival(draft, preview, t), WorldState.clock_text(sets_off, t, false)]
	return "%s: %s, %s, if sent now." % [length, arrival(draft, preview, t), state.until_text(t + takes, t)]


## The ground the way covers, and the water it crosses.
static func _way(route: Dictionary) -> String:
	var parts := PackedStringArray()
	if str(route.get("ground", "")) != "":
		parts.append(str(route.ground))
	for crossing: String in route.get("crossings", []):
		parts.append(crossing)
	return "" if parts.is_empty() else "%s." % Describe.sentence("; ".join(parts))


## The enemy units the way passes near, where the side's reports put
## them.
static func _passes(state: WorldState, route: Dictionary) -> String:
	var near: Array[String] = []
	for passing: Dictionary in route.get("passes", []):
		var label := str(passing.get("enemy", ""))
		var square := float(state.enemy(label).get("square_m", 10))
		near.append("%s (%s)" % [label, Describe.distance(float(passing.get("m", 0)), square)])
	return "" if near.is_empty() else "It passes near %s, as your side last reported." % Describe.listed(near)


## What the unit would recover by the order, and when, or why it would
## recover nothing.
static func _recovery(state: WorldState, draft: OrderDraft, preview: Dictionary, t: float) -> Array:
	var expected: Dictionary = preview.get("recovery", {})
	if expected.is_empty():
		return ["", Look.TEXT]
	var says := Describe.recovery(state, state.unit(draft.unit).merged({"recovery": expected}, true), t)
	return ["%s." % says, Look.CONTACT if (expected.get("steps", []) as Array).is_empty() else Look.TEXT]


## The objectives the unit would stand on, and whether it could take
## them.
static func _objectives(state: WorldState, preview: Dictionary) -> Array:
	var names: Array[String] = []
	var ours := 0
	for index: float in preview.get("objectives", []):
		if index < state.objectives.size():
			names.append(str((state.objectives[int(index)] as Dictionary).get("name", "")))
			ours += 1 if state.hold_of(int(index)).holder == "own" else 0
	if names.is_empty():
		return ["", Look.TEXT]
	var where := "There" if preview.has("route") else "Here"
	var them := "it" if names.size() == 1 else "them"
	if preview.has("cannot_take"):
		var why: String = CANNOT_TAKE.get(str(preview.cannot_take), "it isn't able to")
		return ["%s it stands on %s, but can't take %s: %s." % [where, Describe.listed(names), them, why], Look.CONTACT]
	if ours == names.size():
		return ["%s it stands on %s, which your side holds." % [where, Describe.listed(names)], Look.TEXT]
	return ["%s it takes %s, unless an enemy is on %s." % [where, Describe.listed(names), them], Look.GOOD]


## Where the unit would fall back to, or why it would find nowhere.
static func _fall_back(state: WorldState, draft: OrderDraft, preview: Dictionary, t: float) -> Array:
	var back: Dictionary = preview.get("fall_back", {})
	if back.is_empty():
		return ["", Look.TEXT]
	var here := state.place_of(state.unit(draft.unit), t)
	var from: Dictionary = back.get("from", {})
	var away := here.distance_to(Vector2(float(from.get("x", 0)), float(from.get("y", 0)))) > ELSEWHERE_M
	var falls := "If it has to fall back%s" % (" from there" if away else "")
	if draft.response == "withdraw":
		falls = "On contact%s" % (" there" if away else "")
	if back.has("to"):
		return ["%s, it goes to %s: %s." % [falls, (back.to as Dictionary).get("grid", ""), back.get("why", "")], Look.TEXT]
	return ["%s, it finds no safe way: %s." % [falls, back.get("why", "")], Look.CONTACT]
