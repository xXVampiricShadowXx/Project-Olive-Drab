# SPDX-License-Identifier: AGPL-3.0-or-later
## The client's checks, without a window. From the repository's top folder,
## after `cargo run -p olive-drab -- client-map`:
##
##     godot --headless --path client --import
##     godot --headless --path client --script res://tests/run_tests.gd
##
## They read the map and check what the client works out from it against
## what the Rust side wrote, check what the client makes of the server's
## messages, then run the main screen, zoom and pan it, press its keys and
## buttons, and play alone in a world that it has the olive-drab program
## run. With a world served to them, they join it too: see
## tests/live_checks.gd. They exit with 1 when a check fails or anything
## logs an error or a warning, and with 0 otherwise.
extends SceneTree

const MapChecks := preload("res://tests/map_checks.gd")
const WorldChecks := preload("res://tests/world_checks.gd")
const ScreenChecks := preload("res://tests/screen_checks.gd")
const SoloChecks := preload("res://tests/solo_checks.gd")
const LiveChecks := preload("res://tests/live_checks.gd")


## Counts what Godot logs as errors and warnings while the checks run.
class Watch:
	extends Logger

	var lines: Array[String] = []
	## Whether a script failed: that stops the check it was in part way.
	var script_failed := false
	var _lock := Mutex.new()

	func _log_error(
		function: String,
		file: String,
		line: int,
		code: String,
		rationale: String,
		_editor_notify: bool,
		error_type: int,
		_script_backtraces: Array[ScriptBacktrace]
	) -> void:
		var kind := "warning" if error_type == ERROR_TYPE_WARNING else "error"
		var what := rationale if rationale != "" else code
		_lock.lock()
		lines.append("%s: %s (%s, %s:%d)" % [kind, what, function, file, line])
		script_failed = script_failed or error_type == ERROR_TYPE_SCRIPT
		_lock.unlock()

	func _log_message(_message: String, _error: bool) -> void:
		pass


## How long the checks may take, in seconds; with a world to join, the
## longer.
const TIME_LIMIT := 120.0
const LIVE_TIME_LIMIT := 240.0

var _watch := Watch.new()
var _checks := 0
var _failures: Array[String] = []
var _finished := false
var _time_limit := TIME_LIMIT


func _initialize() -> void:
	OS.add_logger(_watch)
	# A script error stops the check it is in, which would then never
	# finish; so each frame looks for one, and for the time running out.
	process_frame.connect(_on_frame)
	_load_every_script()
	var check := _check
	var map := MapData.find("")
	_check(map.error == "", "the map reads: %s" % map.error)
	var map_checks := MapChecks.new(check)
	if map.error == "":
		map_checks.run(map)
	map_checks.check_missing_maps()
	var world_checks := WorldChecks.new(check)
	world_checks.run()
	await world_checks.check_unreachable(self)
	await world_checks.check_orders_panel(self)
	var screen_checks := ScreenChecks.new(check)
	screen_checks.run()
	await screen_checks.check_camera(self)
	if map.error == "":
		await map_checks.check_main_screen(self)
		await screen_checks.check_world_screen(self, map)
		await SoloChecks.new(check).run(self)
	var live := LiveChecks.new(check)
	if live.wanted():
		_time_limit = LIVE_TIME_LIMIT
		await live.run(self)
	_finish()


## Loads every script, so that one with an error fails the checks even if
## nothing here uses it.
func _load_every_script() -> void:
	var folders: Array[String] = ["res://scripts", "res://addons", "res://packaging"]
	while not folders.is_empty():
		var folder: String = folders.pop_back()
		for sub in DirAccess.get_directories_at(folder):
			folders.append(folder.path_join(sub))
		for file in DirAccess.get_files_at(folder):
			if file.get_extension() == "gd":
				var script := load(folder.path_join(file)) as GDScript
				_check(script != null and script.can_instantiate(), "%s loads" % file)


func _on_frame() -> void:
	if _finished:
		return
	if _watch.script_failed:
		_failures.append("a script failed, so the checks stopped")
		_finish()
	elif Time.get_ticks_msec() > _time_limit * 1000.0:
		_failures.append("the checks took longer than %d seconds" % _time_limit)
		_finish()


func _check(ok: bool, what: String) -> void:
	_checks += 1
	if not ok:
		_failures.append(what)


func _finish() -> void:
	if _finished:
		return
	_finished = true
	OS.remove_logger(_watch)
	for line in _watch.lines:
		_failures.append("logged %s" % line)
	if _failures.is_empty():
		print("All %d checks passed." % _checks)
		quit(0)
		return
	for failure in _failures:
		printerr("FAILED: %s" % failure)
	printerr("%d of %d checks failed." % [_failures.size(), _checks])
	quit(1)
