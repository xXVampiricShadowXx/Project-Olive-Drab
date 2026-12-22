# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of playing alone, with the olive-drab program itself: the main
## screen has it make a world, joins it, gives a first order by the guide's
## steps, starts the clock, leaves, and goes on with the world later.
extends RefCounted

const Tools := preload("res://tests/tools.gd")
## How long the program may take over anything, in seconds.
const LIMIT := 30.0

var check: Callable
var _tree: SceneTree
var _main: Node
var _join: JoinScreen
var _bar: TopBar
var _session: Session
var _local: LocalWorld


## Worlds that are gone once they are removed: checks leave the system's
## trash alone.
class PassingWorlds:
	extends SoloWorlds

	func remove(folder: String) -> Error:
		Tools.clear(folder)
		return OK


func _init(check_with: Callable) -> void:
	check = check_with


func run(tree: SceneTree) -> void:
	_tree = tree
	check.call(FileAccess.file_exists(LocalWorld.find_program()), "the olive-drab program is built: %s" % LocalWorld.find_program())
	check.call(FileAccess.file_exists(LocalWorld.home().path_join(LocalWorld.SCENARIO)), "its scenario is beside it")
	var files := Tools.folder("solo")
	tree.root.size = Vector2i(1600, 900)
	_main = (load("res://main.tscn") as PackedScene).instantiate()
	_main.set("kept_in", files)
	tree.root.add_child(_main)
	await tree.process_frame
	_main.set("_solo", PassingWorlds.new(files.path_join("solo")))
	_join = _main.get_node("Screen/JoinScreen")
	_bar = _main.get_node("Screen/TopBar")
	_session = _main.get_node("Session")
	_local = _main.get_node("LocalWorld")
	await _check_no_program()
	if await _check_new_world():
		await _check_guide()
		await _check_going_on(files)
		await _check_other_version(files)
		await _check_two_worlds()
	_main.queue_free()
	await tree.process_frame
	check.call(await Tools.until(tree, func() -> bool: return not OS.is_process_running(_last_pid), LIMIT), "the program stops when the client does")
	Tools.clear(files)


var _last_pid := 0


## A program that is missing, or stops without a word, is told of in plain
## words.
func _check_no_program() -> void:
	var program := _local.program
	_local.program = "/no/such/olive-drab"
	_press(_join, "Start a new day")
	check.call(_join.status_text().contains("is not with the client"), "with no program, the first screen says so: %s" % _join.status_text())
	check.call(not _button(_join, "Start a new day").disabled, "and the player can try again")
	if FileAccess.file_exists("/bin/false"):
		_local.program = "/bin/false"
		_press(_join, "Start a new day")
		await Tools.until(_tree, func() -> bool: return not _local.running(), LIMIT)
		check.call(_join.status_text().ends_with("the olive-drab program stopped."), "and when it stops without a word: %s" % _join.status_text())
	_local.program = program


func _check_new_world() -> bool:
	_press(_join, "Start a new day")
	check.call(_button(_join, "Start a new day").disabled and _button(_join, "Join").disabled, "while a world starts, the buttons wait")
	await _until_playing()
	check.call(_main.call("playing"), "the player starts a world alone, and joins it: %s" % _join.status_text())
	if not _main.call("playing"):
		return false
	var state := _session.state
	check.call(state.side_id() == "nato" and state.commands("N1"), "they command NATO's units")
	check.call(not state.begun() and _bar.clock_text() == "D1 08:00", "the world waits at its start: %s" % _bar.clock_text())
	check.call(_button(_bar, "Start the clock").visible, "and the player can start its clock")
	return true


## The guide opens by itself, and goes on as the player does what it says.
func _check_guide() -> void:
	var state := _session.state
	var guide: GuideCard = (_main.get_node("Screen/SituationList") as SituationList).guide
	var orders: OrdersPanel = _main.get_node("Screen/OrdersPanel")
	var camera: MapCamera = _main.get_node("MapCamera")
	check.call(guide.is_open() and guide.full_text().begins_with("Your mission (1 of 8)\nHold Sejny"), "the guide opens with the side's mission: %s" % guide.full_text())
	_press(guide, "Next")
	check.call(guide.step() == GuideCard.Step.LOOK, "then it asks to look around: %s" % guide.full_text())
	camera.zoom_at(Vector2(800.0, 500.0), 2.0)
	await _until_step(guide, GuideCard.Step.PICK, "once the player has zoomed")
	_main.call("_on_unit_picked", "N2")
	await _until_step(guide, GuideCard.Step.PLACE, "once they picked a unit")
	check.call(guide.full_text().contains("where N2 should go"), "and names the unit: %s" % guide.full_text())
	orders.place(Vector2(5300.0, 5000.0))
	await _until_step(guide, GuideCard.Step.CONTACT, "once they said where it goes")
	orders.draft.response = "hold"
	orders.refresh()
	await _until_step(guide, GuideCard.Step.SEND, "once they said what it does on contact")
	orders.send()
	await _until_step(guide, GuideCard.Step.BEGIN, "once the server took the order: %s" % orders.status_text())
	check.call(guide.full_text().contains(", until 22:00, "), "and says when the world ends: %s" % guide.full_text())
	check.call(state.unit("N2").has("route") or state.unit("N2").has("waiting"), "the unit has its order before the clock starts: %s" % state.unit("N2"))
	_press(_bar, "Start the clock")
	await _until_step(guide, GuideCard.Step.WAIT, "once the clock started")
	await Tools.until(_tree, func() -> bool: return _bar.clock_text() != "D1 08:00:00", LIMIT)
	check.call(state.begun() and _bar.clock_text().begins_with("D1 08:00:0") and _bar.clock_text() != "D1 08:00:00", "which runs in real time: %s" % _bar.clock_text())
	check.call(not _button(_bar, "Start the clock").is_visible_in_tree(), "and cannot be started again")
	_press(guide, "Done")
	check.call(not guide.is_open() and guide.was_seen(), "then the guide closes, and won't open by itself again")
	_press(_bar, "Guide")
	check.call(guide.is_open() and guide.full_text().begins_with("Your mission (1 of 7)"), "but its button opens it, without the clock's step: %s" % guide.full_text())
	_press(_bar, "Guide")
	check.call(not guide.is_open(), "and closes it")


func _until_step(guide: GuideCard, step: GuideCard.Step, when: String) -> void:
	await Tools.until(_tree, func() -> bool: return guide.step() == step, LIMIT)
	check.call(guide.step() == step, "the guide goes on to \"%s\" %s, not to \"%s\"" % [GuideCard.TITLES[step], when, GuideCard.TITLES[guide.step()]])


## The player leaves the world, which runs on, and goes on with it.
func _check_going_on(files: String) -> void:
	_press(_bar, "Leave")
	check.call(_join.visible and _join.status_text().contains("runs on without you"), "leaving goes back to the first screen: %s" % _join.status_text())
	check.call(_join.solo.list_text().begins_with("It runs on, and ends in 13 h 59 min"), "which lists the world: %s" % _join.solo.list_text())
	check.call(SeatStore.new(files.path_join("seats.cfg")).seats().is_empty(), "its seat isn't kept to take again: its address won't be the same")
	# At once, before the program has stopped.
	_press(_join, "Go on")
	await _until_playing()
	var state := _session.state
	check.call(_main.call("playing") and state.begun(), "the player can go on with it: %s" % _join.status_text())
	check.call(state.now(Time.get_ticks_msec()) > 28800.0, "its clock ran on: %s" % _bar.clock_text())
	var before: Array = state.entries.filter(func(entry: Dictionary) -> bool: return str(entry.text).contains("N2-1"))
	check.call(not before.is_empty(), "and the order given before is in its log")
	var guide: GuideCard = (_main.get_node("Screen/SituationList") as SituationList).guide
	check.call(not guide.is_open(), "the guide stays closed")
	_main.call("leave")
	await _until_stopped()


## A world that another version made goes on only if the player says so.
func _check_other_version(files: String) -> void:
	var journal: String = files.path_join("solo/sejny-day-1/orders.jsonl")
	var text := FileAccess.get_file_as_string(journal)
	check.call(text.contains("\"entries\":"), "the world's journal has checks: %s" % text.left(200))
	var file := FileAccess.open(journal, FileAccess.WRITE)
	file.store_string(text.replace("\"entries\":", "\"entries\":9"))
	file.close()
	_press(_join, "Go on")
	await _until_stopped()
	check.call(not _main.call("playing") and _join.status_text().begins_with("Another version of Olive Drab made this world"), "a world another version made says so: %s" % _join.status_text())
	_press(_join, "Go on anyway")
	await _until_playing()
	check.call(_main.call("playing"), "and goes on if the player says so: %s" % _join.status_text())
	_main.call("leave")
	await _until_stopped()


## A world on the other side, beside the first; and worlds can be removed.
func _check_two_worlds() -> void:
	_press(_join, "Russia")
	_press(_join, "Start a new day")
	await _until_playing()
	check.call(_session.state.side_id() == "russia", "the player can command Russia instead: %s" % _join.status_text())
	var guide: GuideCard = (_main.get_node("Screen/SituationList") as SituationList).guide
	check.call(guide.is_open() and guide.full_text().begins_with("Your mission (1 of 2)\nTake Sejny"), "in a new world, the guide still tells the mission: %s" % guide.full_text())
	_main.call("leave")
	check.call(_join.solo.list_text().split("\n").size() == 2 and _join.solo.list_text().begins_with("Its clock waits for you"), "both worlds are listed, the last played first: %s" % _join.solo.list_text())
	# At once, while the program still saves it.
	_press(_join, "Remove")
	await Tools.until(_tree, func() -> bool: return not _join.solo.list_text().contains("\n"), LIMIT)
	check.call(not _local.running() and _join.solo.list_text().begins_with("It runs on"), "a world can be removed: %s" % _join.solo.list_text())
	check.call(_solo_folders().size() == 1, "with all that is in its folder: %s" % [_solo_folders()])
	# The client closes while it plays.
	_press(_join, "Go on")
	await _until_playing()
	_last_pid = int(_local.get("_pid"))
	check.call(_last_pid > 0, "the program runs")
	# The world may end before its time, once a side can fight no more.
	_session.state.clock["ended"] = true
	_session.changed.emit({"all": true})
	var world: Dictionary = (_main.get("_solo") as SoloWorlds).worlds()[0]
	check.call(SoloWorlds.standing(world, float(world.began)) == "It is over", "the first screen will say that it is over: %s" % world)


## The folders of the worlds on this computer.
func _solo_folders() -> PackedStringArray:
	return DirAccess.get_directories_at((_main.get("kept_in") as String).path_join("solo"))


func _until_playing() -> void:
	await Tools.until(_tree, func() -> bool: return _main.call("playing") or not _button(_join, "Start a new day").disabled, LIMIT)


func _until_stopped() -> void:
	await Tools.until(_tree, func() -> bool: return not _local.running(), LIMIT)


func _press(within: Control, begins: String) -> void:
	var button := _button(within, begins)
	check.call(not button.disabled, "%s can be pressed" % begins)
	button.pressed.emit()


## A button, by how its text begins.
func _button(within: Control, begins: String) -> Button:
	for button: Button in within.find_children("*", "Button", true, false):
		if button.text.begins_with(begins):
			return button
	check.call(false, "there is a button that begins %s" % begins)
	return Button.new()
