# SPDX-License-Identifier: AGPL-3.0-or-later
## What the side knows, in words for the player: a unit, an enemy report,
## an objective, the light and the weather. The words are the server's own
## names for things, such as `tracked-carrier` or `heavy_rain`, written
## out. What it knows of a contact, [ContactWords] says.
class_name Describe
extends RefCounted

## The points of the compass, clockwise from north.
const COMPASS: Array[String] = [
	"north", "north-east", "east", "south-east", "south", "south-west", "west", "north-west"
]


## A name the server gives a thing, in words: `tracked-carrier` becomes
## `tracked carrier`, and `heavy_rain` becomes `heavy rain`.
static func words(server_name: String) -> String:
	return server_name.replace("-", " ").replace("_", " ")


## Text with a capital first letter.
static func sentence(text: String) -> String:
	return text.left(1).to_upper() + text.substr(1)


## Ids listed as people write them: `N1`, `N1 and N2`, `N1, N2 and N3`.
static func listed(ids: Array[String]) -> String:
	if ids.size() <= 1:
		return "".join(ids)
	return "%s and %s" % [", ".join(ids.slice(0, ids.size() - 1)), ids[ids.size() - 1]]


## A distance as people say it, no closer than the square of ground that
## is known: `640 m` or `1.9 km` for a square of 10 m, and `about 600 m`
## or `less than 100 m` for one of 100 m.
static func distance(metres: float, square_m := 10.0) -> String:
	if square_m > 10.0:
		if metres < square_m:
			return "less than %s" % distance(square_m)
		return "about %s" % distance(snappedf(metres, minf(square_m, 500.0)))
	if roundi(metres / 10.0) < 100:
		return "%d m" % (roundi(metres / 10.0) * 10)
	return ("%.1f km" % (metres / 1000.0)).replace(".0 km", " km")


## Which way one place, in metres east and north, lies from another.
static func direction(from: Vector2, to: Vector2) -> String:
	var turned := atan2(to.x - from.x, to.y - from.y)
	return COMPASS[posmod(roundi(turned / (TAU / 8.0)), 8)]


## The light: `Day`, `Twilight` or `Night`.
static func light(state: WorldState) -> String:
	return sentence(words(state.light))


## The weather in force, such as `Heavy rain, poor visibility`, or `Fair
## weather` when there is none.
static func weather(state: WorldState) -> String:
	if state.conditions.is_empty():
		return "Fair weather"
	var named := PackedStringArray()
	for condition: Variant in state.conditions:
		named.append(words(str(condition)))
	return sentence(", ".join(named))


## A unit of the side's own, in a few lines: who it is, how it stands,
## where it is at the time `t`, and what it does.
static func unit(state: WorldState, frame: Dictionary, own: Dictionary, t: float) -> PackedStringArray:
	var lines := PackedStringArray(["%s, %s" % [own.get("id", ""), own.get("name", "")]])
	lines.append(
		"%s: %s, %s, %s"
		% [
			sentence(words(str(own.get("kind", "")))),
			own.get("strength", ""),
			own.get("readiness", ""),
			own.get("preparation", ""),
		]
	)
	match str(own.get("status", "")):
		"coming":
			var comes := float(own.get("arrives", 0))
			var when := WorldState.clock_text(comes, t, false)
			if state.ended():
				lines.append("Never came: it was due at %s" % when)
			else:
				lines.append("Comes onto the map at %s, %s" % [when, state.until_text(comes, t)])
			return lines
		"left":
			var left: Dictionary = own.get("left", {})
			lines.append("Left the map at %s, by %s" % [WorldState.clock_text(float(left.get("at", 0)), t), left.get("way", "")])
			return lines
	lines.append(doing(state, frame, own, t))
	var where := going(state, own, t)
	if where != "":
		lines.append(where)
	if own.has("contact"):
		lines.append("In contact %d" % int(own.contact))
	if state.ended():
		# What it was to do next counts no more.
		return lines
	for line: String in [on_contact(own.get("on_contact", {})), after_contact(own), waiting(state, own, t)]:
		if line != "":
			lines.append(line)
	if waits_for_orders(own):
		lines.append("Waits for orders: a contact ended its last one")
	return lines


## What a unit on the map is doing, and where: `Holding at FE 0010 0020`.
static func doing(state: WorldState, frame: Dictionary, own: Dictionary, t: float) -> String:
	var at := state.place_of(own, t)
	return "%s at %s" % [sentence(str(own.get("posture", ""))), GridRef.of(frame, at.x, at.y)]


## Where a unit is going, and when it is there, or where it was going when
## the world ended. Empty for one that isn't moving.
static func going(state: WorldState, own: Dictionary, t: float) -> String:
	var route: Dictionary = own.get("route", {})
	if route.is_empty():
		return ""
	var to := str((route.get("to", {}) as Dictionary).get("grid", ""))
	if state.ended():
		return "Was on its way to %s when the world ended" % to
	var there := float(route.get("arrives", 0))
	return "Going to %s: there at %s, %s" % [to, WorldState.clock_text(there, t), state.until_text(there, t)]


## An order of a unit's that waits to start, and what for, or empty when
## none does.
static func waiting(state: WorldState, own: Dictionary, t: float) -> String:
	var order: Dictionary = own.get("waiting", {})
	if order.is_empty():
		return ""
	var owes := float(order.get("owes_s", 0))
	var text := "Waits to go on" if order.get("paused", false) else "Waits to carry out its order"
	text += ": %s" % task(order)
	if order.has("starts"):
		var starts := float(order.starts)
		return "%s, at %s, %s: the contact cost it time" % [text, WorldState.clock_text(starts, t), state.until_text(starts, t)]
	text += ", once %s" % ("its contact is over" if own.has("contact") else "it has fallen back")
	if owes > 0.0:
		text += " and %s more have passed, the time the contact cost it" % WorldState.span_text(owes)
	return text


## What an order has its unit do, in words: `move to FE 5372 9802`, `leave
## the map by Polna east`, or `observe`.
static func task(order: Dictionary) -> String:
	var action := str(order.get("action", ""))
	match action:
		"move":
			return "move to %s" % (order.get("to", {}) as Dictionary).get("grid", "")
		"leave":
			return "leave the map by %s" % order.get("by", "")
	return action


## What would become of a unit's order that waits, if its contact ended
## now, or why it goes on once it is out of it, or empty when the server
## says nothing of it.
static func outlook(own: Dictionary) -> String:
	var likely: Dictionary = (own.get("waiting", {}) as Dictionary).get("outlook", {})
	if likely.is_empty():
		return ""
	var why := str(likely.get("why", ""))
	if not own.has("contact"):
		return "It goes on because %s" % why if likely.get("goes_on", false) else ""
	return "If the contact ended now, it would %s, because %s" % ["go on" if likely.get("goes_on", false) else "stay and wait for orders", why]


## What became of a unit's last order that a contact held up, and why, or
## empty when there is nothing to say of one.
static func interrupted(own: Dictionary, t: float) -> String:
	var order: Dictionary = own.get("interrupted", {})
	if order.is_empty():
		return ""
	var at := WorldState.clock_text(float(order.get("at", 0)), t, false)
	var became := "went on at %s, after its contact" if order.get("goes_on", false) else "ended at %s"
	return "Its order to %s %s, because %s" % [task(order), became % at, order.get("why", "")]


## Whether a contact ended a unit's last order, so that it waits for its
## next one.
static func waits_for_orders(own: Dictionary) -> bool:
	var order: Dictionary = own.get("interrupted", {})
	return not order.is_empty() and not order.get("goes_on", false) and own.get("status", "") == "on_map"


## Whether a unit is on its way back from an enemy.
static func falls_back(own: Dictionary) -> bool:
	return own.has("route") and str(own.get("posture", "")) == "withdrawing"


## Whether a unit has somewhere to go that a contact might keep it from:
## its order takes it there now, or waits to.
static func goes_somewhere(own: Dictionary) -> bool:
	if own.has("route") and not falls_back(own):
		return true
	return str((own.get("waiting", {}) as Dictionary).get("action", "")) in ["move", "leave"]


## What a unit with somewhere to go does after a contact, as its order
## says, or empty when that is left to the unit.
static func after_contact(own: Dictionary) -> String:
	return afterwards(str(own.get("after_contact", ""))) if goes_somewhere(own) else ""


## What each choice for a move after a contact has the unit do, or empty
## for leaving it to the unit.
static func afterwards(choice: String) -> String:
	match choice:
		"go_on":
			return "If a contact stops its move, it goes on afterwards"
		"wait":
			return "If a contact stops its move, it waits for orders afterwards"
	return ""


## What a unit that is worn down can count on to recover, or what keeps
## it from recovering, or empty for a unit with nothing to recover.
static func recovery(state: WorldState, own: Dictionary, t: float) -> String:
	var expected: Dictionary = own.get("recovery", {})
	if expected.is_empty():
		return ""
	var steps: Array = expected.get("steps", [])
	var held_up := str(expected.get("held_up", ""))
	var ends_first: bool = expected.get("ends_first", false)
	if steps.is_empty():
		if ends_first:
			return "It doesn't recover before the world ends"
		match held_up:
			"contact":
				return "It doesn't recover while in contact"
			"moving":
				return "It doesn't recover while it moves"
			"waiting":
				return "It doesn't recover while an order waits"
			"observing":
				return "It doesn't recover while it observes"
			"holding":
				return "Holding brings back no strength: reorganizing does"
		return ""
	var parts := PackedStringArray()
	var was := str(own.get("readiness", ""))
	for i in steps.size():
		var step: Dictionary = steps[i]
		var at := float(step.get("at", 0))
		var becomes := str(step.get("readiness", ""))
		if becomes == was:
			becomes = str(step.get("strength", ""))
		else:
			was = becomes
		var when := WorldState.clock_text(at, t, false)
		parts.append("%s at %s" % [becomes, when + ", " + state.until_text(at, t) if i == 0 else when])
	var text := "Recovers undisturbed: %s" % "; ".join(parts)
	if held_up == "holding":
		text += ". Its strength comes back only while it reorganizes"
	elif ends_first:
		text += ". The world ends before it recovers more"
	return text


## The nearest report of the enemy to a unit that is still worth going
## by, and how far its own weapons reach.
static func nearest(state: WorldState, own: Dictionary, t: float) -> String:
	var here := state.place_of(own, t)
	var report := state.nearest_enemy(here)
	if report.is_empty():
		return "No report of the enemy worth going by"
	return "Nearest report: %s, %s, %s" % [report.get("label", ""), beside(report, here), report_age(report, t)]


## Where a report puts an enemy unit, seen from a place: `640 m
## north-east`.
static func beside(report: Dictionary, from: Vector2) -> String:
	var at := Vector2(float(report.get("x", 0)), float(report.get("y", 0)))
	return "%s %s" % [distance(from.distance_to(at), float(report.get("square_m", 0))), direction(from, at)]


## How old a report is: `in view now`, or `12 min old`.
static func report_age(report: Dictionary, t: float) -> String:
	if report.get("in_view", false):
		return "in view now"
	return "%s old" % WorldState.span_text(t - float(report.get("reported", 0)))


## A unit's standing instruction for contact, such as `On contact: hold;
## withdraw when depleted, to FE 5372 9802`, or empty without one.
static func on_contact(given: Dictionary) -> String:
	return "" if given.is_empty() else "On contact: %s" % instruction(given)


## The same without its heading, such as `hold; withdraw when depleted`.
static func instruction(given: Dictionary) -> String:
	if given.is_empty():
		return ""
	var said := str(given.get("response", ""))
	var text := response(said)
	var to_place: Dictionary = given.get("withdraw_to", {})
	var to := str(to_place.get("grid", ""))
	if given.has("withdraw_at"):
		text += "; withdraw when %s" % given.withdraw_at
		if to != "":
			text += ", to %s" % to
	elif to != "":
		text += (" to %s" if said == "withdraw" else "; withdraw to %s") % to
	return text


## A response to contact as people say it, such as `stay in reserve` for
## `reserve`.
static func response(said: String) -> String:
	return "stay in reserve" if said == "reserve" else said


## A report of the enemy at the time `t`, in a few lines: what was seen,
## when, how and how long ago, how far to trust it now, and where.
static func enemy(report: Dictionary, t: float) -> PackedStringArray:
	var lines := PackedStringArray([sentence(str(report.get("label", "enemy")))])
	var seen := float(report.get("reported", 0))
	lines.append(
		"%s at %s, %s"
		% [
			sentence(str(report.get("sight", ""))),
			WorldState.clock_text(seen, t),
			"moving" if report.get("moving", false) else "not moving",
		]
	)
	var source := str(report.get("source", ""))
	if source != "":
		lines.append("From %s" % source)
	if report.get("in_view", false):
		lines.append("In view now")
	else:
		lines.append("%s: now %s" % [report_age(report, t), trust(report)])
	lines.append("In the %d m square at %s" % [int(report.get("square_m", 0)), report.get("grid", "")])
	return lines


## How far to trust a report now: `confirmed`, `reported`, `suspected`, or
## `too old to go by`.
static func trust(report: Dictionary) -> String:
	var now := str(report.get("now", ""))
	return "too old to go by" if now == "none" else now


## Who holds an objective, by its place in the world's list, whether it is
## contested, and what the side's own units on it are doing there.
static func objective(state: WorldState, index: int) -> PackedStringArray:
	var hold := state.hold_of(index)
	var holders := {"own": "Held by your side", "enemy": "Held by the enemy", "": "Held by nobody"}
	var lines := PackedStringArray([holders[hold.holder]])
	if hold.contested:
		lines.append("Contested: units of both sides are on it")
	lines.append_array(standing(state, index))
	return lines


## Each of the side's own units on an objective, and why it doesn't take
## it, if it doesn't.
static func standing(state: WorldState, index: int) -> PackedStringArray:
	var hold := state.hold_of(index)
	var lines := PackedStringArray()
	for own: Dictionary in hold.units:
		var id := str(own.get("unit", ""))
		match str(own.get("cannot_take", "")):
			"holds_no_ground":
				lines.append("%s is on it, but its kind can't take or hold objectives" % id)
			"broken":
				lines.append("%s is on it, but broken: it can't take or hold it" % id)
			"fighting":
				var contact := int(state.unit(id).get("contact", 0))
				var fight := "contact %d" % contact if contact > 0 else "its contact"
				if hold.holder == "own":
					lines.append("%s is on it, in %s" % [id, fight])
				else:
					lines.append("%s is on it, but can't take it before %s is over" % [id, fight])
			_:
				if hold.holder == "own" or not hold.contested:
					lines.append("%s is on it" % id)
				else:
					lines.append("%s is on it, but can't take it while the enemy is too" % id)
	return lines
