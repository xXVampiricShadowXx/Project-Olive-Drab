# SPDX-License-Identifier: AGPL-3.0-or-later
## An order the player is writing for one of their units, before it goes
## to the server: what the unit is to do, where, its standing instruction
## for contact, and what becomes of its move after one.
##
## The draft only puts the order into the protocol's form. Whether the
## unit can carry it out is the server's to say: it takes the order, or
## refuses it with a reason, or the order comes back in the log.
class_name OrderDraft
extends RefCounted

## What a unit can be ordered to do, in the order the panel offers them.
## The first gives it new instructions and leaves the rest be.
const ACTIONS: Array[String] = ["instruct", "move", "hold", "observe", "reorganize", "leave"]
## The responses to contact, in the order the panel offers them.
const RESPONSES: Array[String] = ["hold", "probe", "attack", "prepare", "reserve", "commit", "withdraw"]
## The strengths at which the panel offers to have a unit withdraw
## instead. Once broken, every unit does.
const WITHDRAW_AT: Array[String] = ["pressured", "depleted"]
## What becomes of a move after a contact that stops it, in the order the
## panel offers them; empty leaves it to the unit.
const AFTER_CONTACT: Array[String] = ["", "go_on", "wait"]
## What each order means, for the player, and what [method action_help]
## adds with the world's own numbers.
const ACTION_HELP := {
	"instruct": "Go on with what it is doing. Only its instructions below change.",
	"move": "Right-click the map where it should go. Shift + right-click adds a place to pass on the way.",
	"hold": "Stand where it is, ready to fight.",
	"observe": "Stand where it is and watch: it sees farther, but doesn't recover.",
	"reorganize": "Stand where it is and recover: readiness first, then strength.",
	"leave": "Leave the map for good, by one of your side's ways.",
}
const ACTION_NUMBERS := {
	"hold": "Out of contact, it gets a step of readiness back every {holding}, but no strength.",
	"observe": "It sees {observing} as far as a unit that holds.",
	"reorganize": "Out of contact, a step of readiness takes {reorganizing_for}, and a step of strength {strength}. Meanwhile it sees only {reorganizing} as far as a unit that holds.",
}
## What each response to contact means, for the player; empty is for no
## instruction. [method response_help] adds when the unit withdraws.
const RESPONSE_HELP := {
	"": "Without an instruction, it holds at each exchange, or withdraws if it is depleted, or shaken and outnumbered.",
	"hold": "Stand its ground. It saves its strength, but leaves the enemy the initiative.",
	"probe": "Press lightly, to learn exactly where the enemy is at little risk. That ends its move, unless it is told to go on.",
	"attack": "Press with all it has, to wear the enemy down and drive it back, at a risk to itself. It doesn't advance while it fights.",
	"prepare": "Stand its ground and dig in. Each exchange that doesn't drive it back improves its position, to ready and then fortified.",
	"reserve": "Stay out of the fight while others of its side fight it. On its own, it holds.",
	"commit": "Join the fight with all it has, as in an attack.",
	"withdraw": "Get away at the next exchange. An enemy that presses it with a clear edge can stop it.",
}
## What each choice for a move after a contact means, for the player.
const AFTER_CONTACT_HELP := {
	"": "Once a contact that stopped it is over, it goes on if it was attacking, or if no enemy your side knows of is within {fall_back} of the rest of its way. Otherwise it stays, and waits for your orders.",
	"go_on": "Once a contact that stopped it is over, it goes on, whatever enemy is near its way. Breaking, falling back or an attack beaten off still ends its move.",
	"wait": "Once a contact that stopped it is over, it stays where it is, and waits for your orders.",
}

## The unit's id.
var unit := ""
## One of [constant ACTIONS], or empty until the player chooses.
var action := ""
## Where a move goes, in metres east and north of the map's south-west
## corner, once the player has picked it.
var to := Vector2.ZERO
var has_to := false
## Places to pass on the way, in order.
var via: Array[Vector2] = []
## The way to leave the map by.
var by := ""
## A deliberate move takes at least this long; 0 for as quick as it can.
var at_least_minutes := 0
## The commander's intent, in words.
var purpose := ""
## The response to contact, one of [constant RESPONSES], or empty for no
## standing instruction.
var response := ""
## The strength at which it withdraws instead, or empty.
var withdraw_at := ""
## Where it withdraws to, once picked.
var withdraw_to := Vector2.ZERO
var has_withdraw_to := false
## The grid reference of [member withdraw_to], when it came from the
## server; written from the map's frame otherwise.
var withdraw_to_grid := ""
## What becomes of its move after a contact, one of [constant
## AFTER_CONTACT].
var after_contact := ""


## What an order means, for the player, with the numbers of the world's
## rules, as [member WorldState.rules] gives them.
static func action_help(for_action: String, rules: Dictionary) -> String:
	var help: String = ACTION_HELP[for_action]
	if rules.is_empty() or not ACTION_NUMBERS.has(for_action):
		return help
	var numbers := {
		"holding": _minutes(rules, "holding_minutes"),
		"reorganizing_for": _minutes(rules, "reorganizing_minutes"),
		"strength": _minutes(rules, "strength_minutes"),
		"observing": _times(float(rules.get("observing", 1))),
		"reorganizing": _times(float(rules.get("reorganizing", 1))),
	}
	return "%s %s" % [help, (ACTION_NUMBERS[for_action] as String).format(numbers)]


## How often a contact's exchanges come, by the world's rules, or empty
## when the server did not say.
static func exchange_help(rules: Dictionary) -> String:
	if rules.is_empty():
		return ""
	return (
		"An exchange comes every %s of a contact, or every %s at close quarters."
		% [_minutes(rules, "exchange_minutes"), _minutes(rules, "close_exchange_minutes")]
	)


## What a response to contact means, for the player, and when the unit
## withdraws instead: at the strength `limit` names, or without one, only
## once it is broken.
static func response_help(chosen: String, limit: String) -> String:
	var help: String = RESPONSE_HELP[chosen]
	if chosen in ["", "withdraw"]:
		return help
	match limit:
		"pressured":
			return "%s Once pressured, one step below fresh, it withdraws." % help
		"depleted":
			return "%s Once depleted, two steps below fresh, it withdraws." % help
	if chosen in ["attack", "commit"]:
		return "%s Once depleted, it holds instead, and once broken, it withdraws." % help
	return "%s Once broken, it withdraws." % help


## What a choice for a move after a contact means, for the player, with
## the numbers of the world's rules.
static func after_contact_help(choice: String, rules: Dictionary) -> String:
	return (AFTER_CONTACT_HELP[choice] as String).format({"fall_back": Describe.distance(float(rules.get("fall_back_m", 0)))})


## A draft for a unit, keeping its instructions: an order replaces the
## unit's last one, instructions and all, so a new order that left them
## out would drop them. A unit in contact starts with new instructions
## alone, the usual answer to a contact report, which leave a move that
## waits for the contact to end alone; or, where the server does not take
## those, as `takes` ([member WorldState.takes]) says, with an order to
## hold. Until the player chooses, any other unit has no order.
static func for_unit(own: Dictionary, takes: Array) -> OrderDraft:
	var draft := OrderDraft.new()
	draft.unit = str(own.get("id", ""))
	if own.has("contact"):
		draft.action = "instruct" if takes.has("instruct") else "hold"
	draft.after_contact = str(own.get("after_contact", ""))
	var instruction: Dictionary = own.get("on_contact", {})
	if not instruction.is_empty():
		draft.response = str(instruction.get("response", ""))
		draft.withdraw_at = str(instruction.get("withdraw_at", ""))
		var place: Dictionary = instruction.get("withdraw_to", {})
		if not place.is_empty():
			draft.withdraw_to = Vector2(float(place.get("x", 0)), float(place.get("y", 0)))
			draft.has_withdraw_to = true
			draft.withdraw_to_grid = str(place.get("grid", ""))
	return draft


## Orders the unit to move to a place. With `add_stop`, the place is one
## more to pass on the way: the move goes on from where it went before,
## and an order to leave passes it on the way to its way off the map.
func move_to(point: Vector2, add_stop := false) -> void:
	if add_stop and action == "leave":
		via.append(point)
		return
	if add_stop and action == "move" and has_to:
		via.append(to)
	else:
		via.clear()
	action = "move"
	to = point
	has_to = true


## Orders the unit to leave the map by one of its side's ways.
func leave_by(way: String) -> void:
	if action != "leave":
		via.clear()
	action = "leave"
	by = way


## Orders the unit to hold, observe or reorganize where it stands, or to
## go on as it is under new instructions.
func stand(how: String) -> void:
	action = how
	via.clear()


## Where it withdraws to, if it withdraws.
func set_withdraw_to(point: Vector2) -> void:
	withdraw_to = point
	has_withdraw_to = true
	withdraw_to_grid = ""


func clear_withdraw_to() -> void:
	has_withdraw_to = false
	withdraw_to_grid = ""


## Whether the order goes somewhere: a move, or an order to leave.
func moves() -> bool:
	return action == "move" or action == "leave"


## Whether the order says what becomes of a move after a contact: one that
## goes somewhere, or new instructions for a unit that may be going
## somewhere already.
func can_go_on() -> bool:
	return moves() or action == "instruct"


## What the order still needs before it can go, in words, or empty when
## it is ready.
func missing(frame: Dictionary) -> String:
	match action:
		"":
			return "Choose what it should do, or right-click the map where it should go."
		"move":
			if not has_to:
				return "Right-click the map where it should go."
		"leave":
			if by == "":
				return "Choose the way it leaves by."
	if response == "" and (withdraw_at != "" or has_withdraw_to):
		return "Choose its response to contact, or clear when it withdraws."
	for point: Vector2 in _places():
		if GridRef.of(frame, point.x, point.y) == "":
			return "A place in the order is off the map."
	return ""


## The order in the protocol's form, for [method Session.send_order],
## with each place as a grid reference to 10 m.
func to_order(frame: Dictionary) -> Dictionary:
	var order := {"unit": unit, "action": action}
	if action == "move":
		order["to"] = GridRef.of(frame, to.x, to.y)
	if action == "leave":
		order["by"] = by
	if moves():
		if not via.is_empty():
			var stops: Array[String] = []
			for point: Vector2 in via:
				stops.append(GridRef.of(frame, point.x, point.y))
			order["via"] = stops
		if at_least_minutes > 0:
			order["at_least_minutes"] = at_least_minutes
	if purpose.strip_edges() != "":
		order["purpose"] = purpose.strip_edges()
	var instruction := _instruction(frame)
	if not instruction.is_empty():
		var sent := {"response": instruction.response}
		if instruction.has("withdraw_at"):
			sent["withdraw_at"] = instruction.withdraw_at
		if instruction.has("withdraw_to"):
			sent["withdraw_to"] = instruction.withdraw_to.grid
		order["on_contact"] = sent
	if can_go_on() and after_contact != "":
		order["after_contact"] = after_contact
	return order


## The order in words, a line for each part.
func describe(frame: Dictionary) -> PackedStringArray:
	var lines := PackedStringArray()
	var stops := PackedStringArray()
	for point: Vector2 in via:
		stops.append(GridRef.of(frame, point.x, point.y))
	var passing := " by way of %s" % ", ".join(stops) if not stops.is_empty() else ""
	var taking := ", taking at least %d minutes" % at_least_minutes if at_least_minutes > 0 else ""
	match action:
		"instruct":
			lines.append("Go on with what it is doing.")
		"move":
			if has_to:
				lines.append("Move to %s%s%s." % [GridRef.of(frame, to.x, to.y), passing, taking])
			else:
				lines.append("Move: right-click where to.")
		"leave":
			lines.append("Leave the map by %s%s%s." % [by if by != "" else "a way still to choose", passing, taking])
		"hold":
			lines.append("Hold where it stands.")
		"observe":
			lines.append("Observe from where it stands.")
		"reorganize":
			lines.append("Reorganize where it stands.")
	var instruction := Describe.on_contact(_instruction(frame))
	lines.append(instruction + "." if instruction != "" else "No instruction for contact.")
	if can_go_on() and after_contact != "":
		lines.append("%s." % Describe.afterwards(after_contact))
	if purpose.strip_edges() != "":
		lines.append("Intent: %s" % purpose.strip_edges())
	return lines


## One of the rules' times, such as `30 min` or `2 h`.
static func _minutes(rules: Dictionary, name: String) -> String:
	return WorldState.span_text(float(rules.get(name, 0)) * 60.0).trim_suffix(" 00 min")


## How many times as far, such as `half` or `1.5 times`.
static func _times(number: float) -> String:
	match number:
		0.5:
			return "half"
		2.0:
			return "twice"
	return "%s times" % String.num(number, 2)


## Every place the order names.
func _places() -> Array[Vector2]:
	var places: Array[Vector2] = []
	if action == "move" and has_to:
		places.append(to)
	if moves():
		places.append_array(via)
	if response != "" and has_withdraw_to and withdraw_to_grid == "":
		places.append(withdraw_to)
	return places


## The standing instruction in the server's form, with the place it
## withdraws to as `{x, y, grid}`, or empty for none.
func _instruction(frame: Dictionary) -> Dictionary:
	if response == "":
		return {}
	var instruction := {"response": response}
	if withdraw_at != "":
		instruction["withdraw_at"] = withdraw_at
	if has_withdraw_to:
		var grid := withdraw_to_grid
		if grid == "":
			grid = GridRef.of(frame, withdraw_to.x, withdraw_to.y)
		instruction["withdraw_to"] = {"x": withdraw_to.x, "y": withdraw_to.y, "grid": grid}
	return instruction
