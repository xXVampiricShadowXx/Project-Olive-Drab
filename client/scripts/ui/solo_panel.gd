# SPDX-License-Identifier: AGPL-3.0-or-later
## Playing alone, on the first screen: go on with a world on this computer
## ([SoloWorlds]), or start a new one on either side.
class_name SoloPanel
extends VBoxContainer

## The player starts a new world on a side, `nato` or `russia`.
signal start_requested(side: String)
## The player goes on with one of their worlds, with `accept_changes` if
## another version of the program made it.
signal go_on_requested(world: Dictionary, accept_changes: bool)
## The player puts one of their worlds away.
signal remove_requested(world: Dictionary)

## The sides, and what each has to do.
const SIDES := {
	"nato": "You hold Sejny and every objective around it. A Russian battalion attacks from the south-east, in three waves through the day, and help reaches you from Lithuania and Poland.",
	"russia": "You attack from the south-east with a battalion, in three waves through the day, to take Sejny by 22:00. NATO holds it, and help reaches it from Lithuania and Poland.",
}
## How much of the list of worlds shows at once; it scrolls beyond that.
const MOST_OF_LIST := 150.0
## How often the list says again how the worlds stand, in seconds.
const WORDS_EVERY := 1.0

var _side := "nato"
var _sides := {}
var _about: Label
var _start: Button
var _list: ScrollContainer
var _rows: VBoxContainer
## How each world on the list stands: its label, by the world's folder.
var _standing := {}
var _worlds: Array[Dictionary] = []
## The folder of the world that another version made, once the program has
## said so.
var _changed := ""
var _busy := false
var _since_words := 0.0


func _ready() -> void:
	add_theme_constant_override("separation", 10)
	add_child(Look.heading("Play alone"))
	add_child(Look.paragraph("Command one side of a day at Sejny, on this computer. The other side follows its script."))
	_list = ScrollContainer.new()
	_list.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_list.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	add_child(_list)
	_rows = VBoxContainer.new()
	_rows.size_flags_horizontal = SIZE_EXPAND_FILL
	_rows.add_theme_constant_override("separation", 8)
	_rows.minimum_size_changed.connect(_fit_list)
	_list.add_child(_rows)
	var choice := HBoxContainer.new()
	choice.add_theme_constant_override("separation", 6)
	add_child(choice)
	choice.add_child(Look.label("A new day, as"))
	for side: String in SIDES:
		var button := _button(MapStyle.side_name(side))
		button.toggle_mode = true
		button.pressed.connect(_pick_side.bind(side))
		choice.add_child(button)
		_sides[side] = button
	_about = Look.paragraph()
	add_child(_about)
	add_child(Look.paragraph("The day lasts from 08:00 to 22:00, in real time. Its clock starts when you say so, and then runs on, also while you are away.", Look.SMALL, Look.DIM))
	_start = _button("Start a new day")
	_start.size_flags_horizontal = SIZE_SHRINK_BEGIN
	_start.pressed.connect(func() -> void: start_requested.emit(_side))
	add_child(_start)
	_pick_side(_side)
	show_worlds([])


## Lists the worlds the player has begun, the one played last first.
## `changed` is the folder of one that another version of the program made,
## which goes on only if the player says so.
func show_worlds(worlds: Array[Dictionary], changed := "") -> void:
	_worlds = worlds
	_changed = changed
	_standing.clear()
	for child in _rows.get_children():
		_rows.remove_child(child)
		child.queue_free()
	for world in worlds:
		_rows.add_child(_row(world))
	_list.visible = not worlds.is_empty()
	# The screen's main button: to go on where the player left off, or else
	# to start.
	Look.make_plain(_start)
	if worlds.is_empty() or SoloWorlds.is_over(worlds[0], Time.get_unix_time_from_system()):
		Look.make_main(_start)
	_write()
	_set_buttons()


## While a world starts, or the player joins one, the buttons wait.
func set_busy(busy: bool) -> void:
	_busy = busy
	_set_buttons()


## What the list says, a line for each world, for checks.
func list_text() -> String:
	var said := PackedStringArray()
	for world in _worlds:
		said.append((_standing[world.folder] as Label).text)
	return "\n".join(said)


func _process(delta: float) -> void:
	_since_words += delta
	if visible and _since_words >= WORDS_EVERY:
		_write()


## Says how each world stands now.
func _write() -> void:
	_since_words = 0.0
	var now := Time.get_unix_time_from_system()
	for world in _worlds:
		(_standing[world.folder] as Label).text = "%s." % SoloWorlds.standing(world, now)


func _row(world: Dictionary) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var words := VBoxContainer.new()
	words.size_flags_horizontal = SIZE_EXPAND_FILL
	words.add_theme_constant_override("separation", 0)
	row.add_child(words)
	words.add_child(Look.paragraph("%s, as %s" % [world.get("world", ""), MapStyle.side_name(str(world.get("side", "")))]))
	var standing := Look.paragraph("", Look.SMALL, Look.DIM)
	words.add_child(standing)
	_standing[world.folder] = standing
	var accept: bool = _changed == world.folder
	var over := SoloWorlds.is_over(world, Time.get_unix_time_from_system())
	var go_on := _button("Go on anyway" if accept else ("Look back" if over else "Go on"))
	go_on.size_flags_vertical = SIZE_SHRINK_CENTER
	if world == _worlds[0] and not over:
		Look.make_main(go_on)
	go_on.pressed.connect(func() -> void: go_on_requested.emit(world, accept))
	row.add_child(go_on)
	var remove := _button("Remove", "Put this world in the trash.")
	remove.size_flags_vertical = SIZE_SHRINK_CENTER
	remove.pressed.connect(func() -> void: remove_requested.emit(world))
	row.add_child(remove)
	return row


## A button that takes the keyboard's focus, as the first screen's do.
func _button(text: String, tip := "") -> Button:
	var made := Look.button(text, tip)
	made.focus_mode = FOCUS_ALL
	return made


func _pick_side(side: String) -> void:
	_side = side
	for each: String in _sides:
		(_sides[each] as Button).set_pressed_no_signal(each == side)
	_about.text = SIDES[side]


func _set_buttons() -> void:
	_start.disabled = _busy
	for button: Button in _rows.find_children("*", "Button", true, false):
		button.disabled = _busy


func _fit_list() -> void:
	_list.custom_minimum_size.y = minf(_rows.get_combined_minimum_size().y, MOST_OF_LIST)
