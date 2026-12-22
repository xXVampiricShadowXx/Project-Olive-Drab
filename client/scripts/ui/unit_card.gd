# SPDX-License-Identifier: AGPL-3.0-or-later
## How the picked unit stands, in the side panel: the steps it has left
## of strength, readiness and position, what it is doing and where it is
## going, its contact and its instruction for it, the order that waits and
## what becomes of it, what became of the last one a contact held up, what
## it can count on to recover, and the nearest report of the enemy.
class_name UnitCard
extends VBoxContainer

## Each part that goes by steps: its heading, and its steps in the
## server's words, the lowest first.
const STEPS := {
	"strength": ["Strength", ["broken", "depleted", "pressured", "fresh"]],
	"readiness": ["Readiness", ["shaken", "recovering", "steady"]],
	"preparation": ["Position", ["unprepared", "ready", "fortified"]],
}
## What each part means, for the player.
const STEP_TIPS := {
	"strength": "What it has left to fight with, which counts when the two sides' numbers are compared. Broken, it fights no more, and can't take or hold objectives.",
	"readiness": "How steady its people are. A shaken unit can give the enemy an edge, and falls back sooner when outnumbered.",
	"preparation": "How well it is dug in where it stands, which gives it an edge over an enemy that presses. It loses this when it moves.",
}
## Room for a unit in contact, so that the log below keeps still as the
## card's lines come and go.
const LEAST_HEIGHT := 205.0

var _title: Label
var _steps: HBoxContainer
var _marks := {}
var _words := {}
var _lines := {}


func _ready() -> void:
	add_theme_constant_override("separation", 3)
	custom_minimum_size.y = LEAST_HEIGHT
	_title = Look.label("", Look.BODY, Look.HEADING)
	_title.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	add_child(_title)
	_steps = HBoxContainer.new()
	add_child(_steps)
	for part: String in STEPS:
		var column := VBoxContainer.new()
		column.size_flags_horizontal = SIZE_EXPAND_FILL
		column.add_theme_constant_override("separation", 0)
		column.tooltip_text = STEP_TIPS[part]
		column.mouse_filter = MOUSE_FILTER_STOP
		_steps.add_child(column)
		column.add_child(Look.label(STEPS[part][0], Look.SMALL - 1, Look.DIM))
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 5)
		row.mouse_filter = MOUSE_FILTER_IGNORE
		column.add_child(row)
		_marks[part] = StepMarks.new()
		(_marks[part] as StepMarks).mouse_filter = MOUSE_FILTER_IGNORE
		row.add_child(_marks[part])
		_words[part] = Look.label("", Look.SMALL)
		row.add_child(_words[part])


## Asks the player to pick a unit, which they can give orders until the
## world has `ended`.
func show_none(ended: bool) -> void:
	_title.hide()
	_steps.hide()
	var why := "how it stands." if ended else "what it is doing, and to give it orders."
	_say({"doing": ["Pick a unit in the list or on the map to see %s" % why, Look.DIM]})


## Shows one of the side's units as it stands at the time `t`.
func show_unit(state: WorldState, frame: Dictionary, own: Dictionary, t: float) -> void:
	_title.show()
	_title.text = "%s, %s" % [own.get("id", ""), own.get("name", "")]
	_steps.show()
	for part: String in STEPS:
		var word := str(own.get(part, ""))
		var steps: Array = STEPS[part][1]
		(_marks[part] as StepMarks).show_steps(maxi(steps.find(word), 0), steps.size() - 1, _step_colour(part, word))
		(_words[part] as Label).text = word
	_say(_what_it_does(state, frame, own, t))


## Everything the card says, for checks.
func full_text() -> String:
	var said := PackedStringArray([_title.text])
	for part: String in _words:
		said.append((_words[part] as Label).text)
	for child in get_children().slice(2):
		var line := child as Label
		if line.visible:
			said.append(line.text)
	return "\n".join(said).replace("\u00a0", " ")


## The lines under the steps, each with its colour, by what they tell.
func _what_it_does(state: WorldState, frame: Dictionary, own: Dictionary, t: float) -> Dictionary:
	var kind := Describe.sentence(Describe.words(str(own.get("kind", ""))))
	var status := str(own.get("status", ""))
	if status != "on_map":
		var lines := Describe.unit(state, frame, own, t)
		return {"doing": ["%s. %s" % [kind, lines[lines.size() - 1]], Look.TEXT]}
	var said := {"doing": ["%s, %s" % [kind, _lower(Describe.doing(state, frame, own, t))], Look.TEXT]}
	said["route"] = [Describe.going(state, own, t), Look.TEXT]
	if Describe.waits_for_orders(own) and not state.ended():
		said["interrupted"] = ["%s. It waits for orders" % Describe.interrupted(own, t), Look.CONTACT]
	else:
		said["interrupted"] = [Describe.interrupted(own, t), Look.TEXT]
	if own.has("contact"):
		var number := int(own.contact)
		said["contact"] = ["In contact %d. %s" % [number, ContactWords.next(state, state.contact(number), t)], Look.CONTACT]
	if not state.ended():
		said.merge(_what_it_is_to_do(state, own, t))
	var can := state.kind_of(own)
	if not can.get("holds_ground", true):
		said["ground"] = ["Its kind can't take or hold objectives", Look.TEXT]
	var reach := float(can.get("weapon_m", 0))
	var armed := "Its weapons reach %s. " % Describe.distance(reach) if reach > 0.0 else ""
	said["enemy"] = [armed + Describe.nearest(state, own, t), Look.DIM]
	return said


## The lines on what is still to come for a unit: its instruction for
## contact, the order that waits and what becomes of it, and what it can
## count on to recover.
func _what_it_is_to_do(state: WorldState, own: Dictionary, t: float) -> Dictionary:
	var said := {}
	var instruction := Describe.on_contact(own.get("on_contact", {}))
	if own.has("contact"):
		if instruction != "":
			said["instruction"] = ["%s. A new instruction counts from the next exchange" % instruction, Look.TEXT]
		elif state.commands(str(own.get("id", ""))):
			said["instruction"] = ["It needs an instruction by then", Look.CONTACT]
	elif instruction != "":
		said["instruction"] = [instruction, Look.TEXT]
	else:
		said["instruction"] = ["No instruction for contact", Look.DIM]
	# An order that waits says what becomes of it, if that is in question.
	var waiting := Describe.waiting(state, own, t)
	var outlook := Describe.outlook(own)
	if outlook != "":
		waiting += ". %s" % outlook
	else:
		said["after_contact"] = [Describe.after_contact(own), Look.TEXT]
	said["waiting"] = [waiting, Look.TEXT]
	said["recovery"] = [Describe.recovery(state, own, t), Look.TEXT]
	return said


## Writes each line, in the order given, and hides the rest.
func _say(said: Dictionary) -> void:
	for key: String in _lines:
		if not said.has(key):
			(_lines[key] as Label).hide()
	var place := 2
	for key: String in said:
		if not _lines.has(key):
			_lines[key] = Look.paragraph("", Look.BODY - 1)
			add_child(_lines[key])
		var line: Label = _lines[key]
		var words := Look.unbroken(str(said[key][0]))
		if line.text != words:
			line.text = words
		line.add_theme_color_override("font_color", said[key][1])
		line.visible = line.text != ""
		if line.get_index() != place:
			move_child(line, place)
		place += 1


static func _step_colour(part: String, word: String) -> Color:
	if part == "strength":
		return MapStyle.STRENGTH.get(word, Look.TEXT)
	return Look.GOOD if word in ["steady", "fortified"] else MapStyle.STRENGTH["pressured"]


static func _lower(text: String) -> String:
	return text.left(1).to_lower() + text.substr(1)
