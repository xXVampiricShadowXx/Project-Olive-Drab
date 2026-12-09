# SPDX-License-Identifier: AGPL-3.0-or-later
## Writes the license notices of the Godot engine the client runs on, and of
## the parts built into it, to the file named after `--`:
##
##     godot --headless --path client --script res://packaging/notices.gd -- godot.txt
##
## Every desktop build carries the file, since the client's program is
## Godot's. Run it with the Godot the builds are exported with, so that the
## notices are that version's.
extends SceneTree


func _initialize() -> void:
	var args := OS.get_cmdline_user_args()
	if args.size() != 1:
		printerr("Name the file to write after --, as in: -- godot.txt")
		quit(1)
		return
	var text := notices()
	var file := FileAccess.open(args[0], FileAccess.WRITE)
	if file == null:
		printerr("Could not write %s: %s" % [args[0], error_string(FileAccess.get_open_error())])
		quit(1)
		return
	file.store_string(text)
	file.close()
	print("Wrote Godot's license notices to %s." % args[0])
	quit(0)


## Godot's own license, then each part built into it with its copyright and
## license, then the text of each of those licenses.
static func notices() -> String:
	var lines := PackedStringArray()
	lines.append("The desktop client runs on Godot Engine %s." % Engine.get_version_info().string)
	lines.append("")
	lines.append(Engine.get_license_text())
	lines.append("")
	lines.append("Godot Engine is built with these parts, under these licenses.")
	for component: Dictionary in Engine.get_copyright_info():
		lines.append("")
		lines.append(str(component.name))
		for part: Dictionary in component.parts:
			for holder: String in part.copyright:
				lines.append("  Copyright: %s" % holder)
			lines.append("  License: %s" % part.license)
	var texts := Engine.get_license_info()
	var names: Array = texts.keys()
	names.sort()
	for license: String in names:
		lines.append("")
		lines.append("")
		lines.append("License: %s" % license)
		lines.append("")
		lines.append(str(texts[license]))
	return "\n".join(lines) + "\n"
