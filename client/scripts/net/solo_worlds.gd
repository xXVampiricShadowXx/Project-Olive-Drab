# SPDX-License-Identifier: AGPL-3.0-or-later
## The worlds the player plays alone on this computer, each in a folder of
## its own among the game's files (Godot's `user://`). The program that
## runs a world keeps the world there ([LocalWorld]); the client adds a
## note of what it says of it while it doesn't run.
class_name SoloWorlds
extends RefCounted

const PATH := "user://solo"
## The client's note, beside the program's own files in a world's folder.
const NOTE := "client.cfg"

var _path := PATH


func _init(path := PATH) -> void:
	_path = path


## The worlds, the one played last first: each with its `folder`, the
## `side` the player commands, the `world`'s name, when it was `used`, and
## once its clock has started, when it `began` and when it `ends`: Unix
## times. One that the player saw end, maybe before its time, is `over`.
func worlds() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	if not DirAccess.dir_exists_absolute(_path):
		return out
	for name in DirAccess.get_directories_at(_path):
		var folder := _path.path_join(name)
		var note := ConfigFile.new()
		if note.load(folder.path_join(NOTE)) != OK:
			continue
		var world := {"folder": folder}
		for key in note.get_section_keys("world"):
			world[key] = note.get_value("world", key)
		out.append(world)
	out.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return float(a.get("used", 0)) > float(b.get("used", 0)))
	return out


## A folder for a new world.
func new_folder() -> String:
	var number := 1
	while DirAccess.dir_exists_absolute(_path.path_join("sejny-day-%d" % number)):
		number += 1
	return _path.path_join("sejny-day-%d" % number)


## Notes what the program said of the world in a folder, and that it is
## played now.
func remember(folder: String, said: Dictionary) -> void:
	var path := folder.path_join(NOTE)
	var note := ConfigFile.new()
	# No note yet is a new world.
	note.load(path)
	for key: String in ["side", "world"]:
		if said.has(key):
			note.set_value("world", key, str(said[key]))
	for key: String in ["began", "ends"]:
		if said.has(key):
			note.set_value("world", key, int(said[key]))
	if said.get("over", false):
		note.set_value("world", "over", true)
	note.set_value("world", "used", Time.get_unix_time_from_system())
	var error := note.save(path)
	if error != OK:
		push_warning("Could not write %s: %s" % [path, error_string(error)])


## Puts a world away, in the system's trash, where the player can still get
## it back.
func remove(folder: String) -> Error:
	return OS.move_to_trash(ProjectSettings.globalize_path(folder))


## Whether a world's day is over at a moment, as a Unix time.
static func is_over(world: Dictionary, now: float) -> bool:
	return world.get("over", false) or (world.has("ends") and float(world.ends) <= now)


## How a world stands at a moment, as a Unix time, in words: `Its clock
## waits for you to start it`, `It runs on, and ends in 8 h 40 min` or `It
## is over`.
static func standing(world: Dictionary, now: float) -> String:
	if not world.has("ends"):
		return "Its clock waits for you to start it"
	if is_over(world, now):
		return "It is over"
	return "It runs on, and ends in %s" % WorldState.span_text(float(world.ends) - now)
