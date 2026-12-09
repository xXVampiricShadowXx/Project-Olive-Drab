# SPDX-License-Identifier: AGPL-3.0-or-later
## Adds the export plugin that puts the client's maps into its exports.
## Only Godot's editor runs it.
@tool
extends EditorPlugin

var _maps: EditorExportPlugin


func _enter_tree() -> void:
	_maps = preload("map_export.gd").new()
	add_export_plugin(_maps)


func _exit_tree() -> void:
	remove_export_plugin(_maps)
	_maps = null
