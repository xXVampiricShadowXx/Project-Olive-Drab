# SPDX-License-Identifier: AGPL-3.0-or-later
## The guide: a card at the top of the list down the left of the map, which
## takes a new player from their side's mission through a first order, a
## step at a time. A step that asks for something gives way to the next
## once the player has done it, whether then or before it was asked.
##
## It opens by itself in the worlds the player joins, until they close it
## or come to its end; after that, from the button at the top. In a new
## world of their own, it still tells a player who knows it their mission,
## and that the clock waits for them.
class_name GuideCard
extends PanelContainer

## The guide closed: the player put it away, or came to its end.
signal closed

enum Step { MISSION, LOOK, PICK, PLACE, CONTACT, SEND, BEGIN, WAIT }

const TITLES := {
	Step.MISSION: "Your mission",
	Step.LOOK: "Look around",
	Step.PICK: "Pick a unit",
	Step.PLACE: "Say where it goes",
	Step.CONTACT: "Say what it does on contact",
	Step.SEND: "Send the order",
	Step.BEGIN: "Start the clock",
	Step.WAIT: "Then give it time",
}
## The steps that only tell the player something.
const TELLING: Array[Step] = [Step.MISSION, Step.WAIT]
const PATH := "user://guide.cfg"
## How much closer or farther the map must come for the player to have
## zoomed it.
const ZOOMED := 1.15

## What the player does the steps with, for the main screen to give.
var camera: MapCamera
var orders: OrdersPanel
## Where the client keeps that the guide was seen. Checks keep theirs
## apart.
var path := PATH

var _state: WorldState
## The steps that this world calls for, and those that are done.
var _steps: Array[Step] = []
var _done := {}
## How close the map was when the guide opened.
var _zoom := 1.0
var _title: Label
var _count: Label
var _words: Label
var _next: Button
var _skip: Button


func _init() -> void:
	add_theme_stylebox_override("panel", Look.card(Look.GOOD))
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 4)
	add_child(column)
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 8)
	column.add_child(top)
	_title = Look.heading("")
	_title.size_flags_horizontal = SIZE_EXPAND_FILL
	top.add_child(_title)
	_count = Look.label("", Look.SMALL, Look.DIM)
	top.add_child(_count)
	var away := Look.button("×", "Close the guide. The Guide button at the top opens it again.")
	away.pressed.connect(close)
	top.add_child(away)
	_words = Look.paragraph()
	column.add_child(_words)
	var foot := HBoxContainer.new()
	foot.alignment = BoxContainer.ALIGNMENT_END
	column.add_child(foot)
	_skip = Look.button("Skip", "Go to the next step.")
	_skip.pressed.connect(next)
	foot.add_child(_skip)
	_next = Look.button("Next")
	_next.custom_minimum_size.x = 80.0
	Look.make_main(_next)
	_next.pressed.connect(next)
	foot.add_child(_next)


## Opens the guide at its first step, for a world the player joined.
## `hosts` is whether the player is the one to start its clock.
func open(state: WorldState, hosts: bool) -> void:
	_open([Step.MISSION, Step.LOOK, Step.PICK, Step.PLACE, Step.CONTACT, Step.SEND, Step.BEGIN, Step.WAIT], state, hosts)


## Opens as much of the guide as somebody who has seen it needs in a new
## world of their own.
func brief(state: WorldState) -> void:
	_open([Step.MISSION, Step.BEGIN], state, true)


func is_open() -> bool:
	return _state != null


## Puts the guide away, and remembers that it was seen.
func close() -> void:
	if not is_open():
		return
	_remember()
	put_away()
	closed.emit()


## Puts the guide away for now: the player left the world.
func put_away() -> void:
	_state = null


## Whether the player closed the guide before, or came to its end.
func was_seen() -> bool:
	var config := ConfigFile.new()
	# No file yet is not seen yet.
	return config.load(path) == OK and bool(config.get_value("guide", "seen", false))


## Goes to the next step, or closes the guide after the last.
func next() -> void:
	if is_open():
		_done[step()] = true
		_write()


## The server took an order: the player knows how to give one.
func order_taken() -> void:
	for each: Step in [Step.PICK, Step.PLACE, Step.CONTACT, Step.SEND]:
		_done[each] = true


## The step on show: the first that isn't done, or the last once they all
## are.
func step() -> Step:
	for each in _steps:
		if not _done.has(each):
			return each
	return _steps[-1]


## Everything the card says, for checks.
func full_text() -> String:
	return "%s (%s)\n%s" % [_title.text, _count.text, _words.text.replace("\u00a0", " ")]


func _process(_delta: float) -> void:
	if is_open():
		_write()


## Opens the guide with these steps, as far as the world calls for them.
func _open(steps: Array[Step], state: WorldState, hosts: bool) -> void:
	_state = state
	_done = {}
	_steps = steps
	if str(state.side.get("mission", "")) == "":
		_steps.erase(Step.MISSION)
	if not hosts or state.begun():
		_steps.erase(Step.BEGIN)
	_zoom = camera.px_per_m()
	_write()


## Shows the step that the player is at, or closes the guide once they have
## done them all.
func _write() -> void:
	_see_what_is_done()
	if _steps.all(func(each: Step) -> bool: return _done.has(each)):
		close()
		return
	var now := step()
	_title.text = TITLES[now]
	_count.text = "%d of %d" % [_steps.find(now) + 1, _steps.size()]
	_words.text = Look.unbroken(_say(now))
	_next.visible = now in TELLING
	_next.text = "Done" if now == Step.WAIT else "Next"
	_skip.visible = not now in TELLING
	if now == Step.WAIT:
		_remember()


func _see_what_is_done() -> void:
	var closer := camera.px_per_m() / _zoom
	if closer > ZOOMED or closer < 1.0 / ZOOMED:
		_done[Step.LOOK] = true
	var unit := _picked()
	if unit != "":
		_done[Step.PICK] = true
		if orders.draft.moves() and orders.draft.missing(orders.frame) == "":
			_done[Step.PLACE] = true
		if orders.draft.response != "":
			_done[Step.CONTACT] = true
	if _state.begun():
		_done[Step.BEGIN] = true


## The picked unit, if it can take orders now, or empty.
func _picked() -> String:
	if orders.draft == null or _state.unit(orders.draft.unit).get("status", "") != "on_map":
		return ""
	return orders.draft.unit


## What a step says.
func _say(now: Step) -> String:
	var unit := _picked()
	match now:
		Step.MISSION:
			return str(_state.side.get("mission", ""))
		Step.LOOK:
			return "Turn the mouse wheel over the map to zoom, and drag with the left button to move it. The Home key shows the whole map again. Point at anything to see what it is: objectives are blue where you hold them, and red where the enemy does."
		Step.PICK:
			return "The blue symbols are your units. Click one on the map to give it an order. The list on the right has them all, and says how each one stands."
		Step.PLACE:
			if unit == "":
				return "Pick a unit on the map again. Then right-click the map where it should go."
			return "Right-click the map where %s should go. The map draws the way it would take, and the panel says when it would get there and what it could take. That is only a plan: nothing happens until you send it." % unit
		Step.CONTACT:
			var whom := unit if unit != "" else "a unit"
			return "Under On contact, choose what %s does when it meets the enemy. The panel says what each choice means." % whom
		Step.SEND:
			return "Press Send order, or Enter. The panel says when the order is taken, and the log on the right says what comes of it."
		Step.BEGIN:
			var end := WorldState.clock_text(float(_state.world.get("end", 0)), _state.now(Time.get_ticks_msec()), false)
			return "The enemy waits as long as you do, so give as many of your units their orders first as you like. Then press Start the clock, at the top. From then on the world runs in real time, until %s, and nothing stops it." % end
	return "%s You need not watch it all: when a unit meets the enemy, or waits for orders, a card comes up here. You can close the game too, and come back to the world later from the first screen. It runs on meanwhile." % _pace()


## How long things take in this world, so that the player knows what to
## expect.
func _pace() -> String:
	if float(_state.world.get("speed", 1)) != 1.0:
		return "The world runs on by its own clock, at the top, and never stops."
	var minutes := int(_state.rules.get("exchange_minutes", 0))
	if minutes == 0:
		return "The world runs in real time, so a march or a fight takes as long as it would in the field."
	return "The world runs in real time: a march takes as long as it would in the field, and a fight comes to an exchange only every %d minutes." % minutes


func _remember() -> void:
	if was_seen():
		return
	var config := ConfigFile.new()
	config.set_value("guide", "seen", true)
	var error := config.save(path)
	if error != OK:
		push_warning("Could not keep in %s that the guide was seen: %s" % [path, error_string(error)])
