# SPDX-License-Identifier: AGPL-3.0-or-later
## Puts the maps that `olive-drab client-map` writes into every export of
## the client, as they are. They sit in res://map, where a .gdignore keeps
## Godot's editor from importing them, and so keeps an export from taking
## them too. This adds each map's files to the exported pack, where
## [method MapData.folders] finds them as it finds them in the project.
@tool
extends EditorExportPlugin

## The client's own map folder, as MapData.BUILT_IN_MAPS names it. The
## plugin names it again so that it loads before the class names do, on a
## project's first import.
const MAPS := "res://map"


func _get_name() -> String:
	return "PackMaps"


func _export_begin(
	_features: PackedStringArray, _is_debug: bool, _path: String, _flags: int
) -> void:
	var count := 0
	for map: String in DirAccess.get_directories_at(MAPS):
		var folder := MAPS.path_join(map)
		if not FileAccess.file_exists(folder.path_join("map.json")):
			continue
		for file: String in DirAccess.get_files_at(folder):
			if file.begins_with("."):
				continue
			var path := folder.path_join(file)
			add_file(path, FileAccess.get_file_as_bytes(path), false)
			count += 1
	if count == 0:
		push_error(
			"The export has no map, so the client will say it has none. From the "
			+ "repository's top folder, run: cargo run -p olive-drab -- client-map"
		)
