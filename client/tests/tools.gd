# SPDX-License-Identifier: AGPL-3.0-or-later
## What several of the checks use: folders for the files they write, so
## that they leave the player's own alone, and waiting for something to
## come true.
extends RefCounted


## An empty folder, among the game's files (Godot's `user://`).
static func folder(name: String) -> String:
	var path := "user://check-%s" % name
	clear(path)
	DirAccess.make_dir_recursive_absolute(path)
	return path


## Removes a folder, with all that is in it.
static func clear(path: String) -> void:
	if not DirAccess.dir_exists_absolute(path):
		return
	for sub in DirAccess.get_directories_at(path):
		clear(path.path_join(sub))
	for file in DirAccess.get_files_at(path):
		DirAccess.remove_absolute(path.path_join(file))
	DirAccess.remove_absolute(path)


## Waits for a condition, up to a time limit in seconds, and gives back
## whether it came.
static func until(tree: SceneTree, condition: Callable, limit: float) -> bool:
	var give_up := Time.get_ticks_msec() + int(limit * 1000.0)
	while not condition.call():
		if Time.get_ticks_msec() >= give_up:
			return false
		await tree.process_frame
	return true
