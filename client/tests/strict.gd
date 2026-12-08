# SPDX-License-Identifier: AGPL-3.0-or-later
## Makes every GDScript warning that Godot shows by default an error, by
## writing them to override.cfg, which Godot reads over project.godot.
## CI runs it before the checks, so that a warning fails them:
##
##     godot --headless --path client --script res://tests/strict.gd
extends SceneTree

const WARNINGS := "debug/gdscript/warnings/"
const WARN := 1
const ERROR := 2


func _initialize() -> void:
	var config := ConfigFile.new()
	var count := 0
	for property: Dictionary in ProjectSettings.get_property_list():
		var setting: String = property.name
		if not setting.begins_with(WARNINGS):
			continue
		var level: Variant = ProjectSettings.get_setting(setting)
		# One already an error is from an earlier run's override.cfg.
		if typeof(level) == TYPE_INT and (level == WARN or level == ERROR):
			config.set_value("debug", setting.trim_prefix("debug/"), ERROR)
			count += 1
	var saved := config.save("res://override.cfg")
	if saved != OK:
		printerr("Could not write override.cfg: %s" % error_string(saved))
	else:
		print("override.cfg makes %d warnings errors." % count)
	quit(0 if saved == OK and count > 0 else 1)
