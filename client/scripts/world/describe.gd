# SPDX-License-Identifier: AGPL-3.0-or-later
## What the side knows, in words for the player: a unit, an enemy report,
## the light and the weather. The words are the server's own names for
## things, such as `tracked-carrier` or `heavy_rain`, written out.
class_name Describe
extends RefCounted


## A name the server gives a thing, in words: `tracked-carrier` becomes
## `tracked carrier`, and `heavy_rain` becomes `heavy rain`.
static func words(server_name: String) -> String:
	return server_name.replace("-", " ").replace("_", " ")


## Text with a capital first letter.
static func sentence(text: String) -> String:
	return text.left(1).to_upper() + text.substr(1)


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
			lines.append("Comes onto the map at %s, %s" % [WorldState.clock_text(comes, t, false), state.until_text(comes, t)])
			return lines
		"left":
			var left: Dictionary = own.get("left", {})
			lines.append("Left the map at %s, by %s" % [WorldState.clock_text(float(left.get("at", 0)), t), left.get("way", "")])
			return lines
	var at := state.place_of(own, t)
	lines.append("%s at %s" % [sentence(str(own.get("posture", ""))), GridRef.of(frame, at.x, at.y)])
	var route: Dictionary = own.get("route", {})
	if not route.is_empty():
		var to: Dictionary = route.get("to", {})
		var there := float(route.get("arrives", 0))
		lines.append("Going to %s" % to.get("grid", ""))
		lines.append("There at %s, %s" % [WorldState.clock_text(there, t), state.until_text(there, t)])
	if own.has("contact"):
		lines.append("In contact (contact %d)" % int(own.contact))
	var instruction := on_contact(own.get("on_contact", {}))
	if instruction != "":
		lines.append(instruction)
	return lines


## A unit's standing instruction for contact, such as `On contact: hold;
## withdraw when depleted, to FE 5372 9802`, or empty without one.
static func on_contact(instruction: Dictionary) -> String:
	if instruction.is_empty():
		return ""
	var said := str(instruction.get("response", ""))
	var text := "On contact: %s" % response(said)
	var to_place: Dictionary = instruction.get("withdraw_to", {})
	var to := str(to_place.get("grid", ""))
	if instruction.has("withdraw_at"):
		text += "; withdraw when %s" % instruction.withdraw_at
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
## when and how long ago, how far to trust it now, and where.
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
	var now := str(report.get("now", ""))
	var trust := "too old to go by" if now == "none" else now
	if report.get("in_view", false):
		lines.append("In view now")
	else:
		lines.append("%s old: now %s" % [WorldState.span_text(t - seen), trust])
	lines.append("In the %d m square at %s" % [int(report.get("square_m", 0)), report.get("grid", "")])
	return lines
