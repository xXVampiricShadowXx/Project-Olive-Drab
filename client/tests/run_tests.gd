# SPDX-License-Identifier: AGPL-3.0-or-later
## The client's checks, without a window. From the repository's top folder,
## after `cargo run -p olive-drab -- client-map`:
##
##     godot --headless --path client --import
##     godot --headless --path client --script res://tests/run_tests.gd
##
## It reads the map, checks what the client works out from it against what
## the Rust side wrote, then runs the main screen for a few frames, zooms
## and pans it. It exits with 1 when a check fails or anything logs an
## error or a warning, and with 0 otherwise.
extends SceneTree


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


## How long the checks may take, in seconds.
const TIME_LIMIT := 60.0

var _watch := Watch.new()
var _checks := 0
var _failures: Array[String] = []
var _finished := false


func _initialize() -> void:
	OS.add_logger(_watch)
	# A script error stops the check it is in, which would then never
	# finish; so each frame looks for one, and for the time running out.
	process_frame.connect(_on_frame)
	_load_every_script()
	var map := MapData.find("")
	_check(map.error == "", "the map reads: %s" % map.error)
	if map.error == "":
		_check_map(map)
		_check_grid_refs(map)
		_check_styles(map)
	_check_missing_maps()
	if map.error == "":
		await _check_main_screen()
	_finish()


## Loads every script, so that one with an error fails the checks even if
## nothing here uses it.
func _load_every_script() -> void:
	var folders: Array[String] = ["res://scripts"]
	while not folders.is_empty():
		var folder: String = folders.pop_back()
		for sub in DirAccess.get_directories_at(folder):
			folders.append(folder.path_join(sub))
		for file in DirAccess.get_files_at(folder):
			if file.get_extension() == "gd":
				var script := load(folder.path_join(file)) as GDScript
				_check(script != null and script.can_instantiate(), "%s loads" % file)


func _check_map(map: MapData) -> void:
	_check(map.map_name == "Sejny", "the map is Sejny, not %s" % map.map_name)
	_check(map.width_m == 10000.0 and map.height_m == 10000.0, "the map is 10 km square")
	var cells := int(map.width_m / map.cell_m)
	_check(map.cover.get_width() == cells, "the cover has a pixel a cell")
	_check(map.relief.get_size() == map.cover.get_size(), "the relief matches the cover")
	_check(map.buildings.get_surface_count() == 1, "the buildings make one mesh")
	_check(not map.building_edges.is_empty(), "the buildings have outlines")
	_check(map.sites.size() == 64, "the map has 64 sites, not %d" % map.sites.size())
	_check(map.eastings.size() == 11 and map.northings.size() == 11, "the grid has 11 lines each way")
	var corner := map.to_world(0.0, 0.0)
	_check(corner == Vector2(0.0, map.height_m), "the south-west corner is at the bottom left")
	_check(map.to_map(map.to_world(1234.5, 678.9)).is_equal_approx(Vector2(1234.5, 678.9)), "places go to the plane and back")
	_check(map.contains(Vector2(5000, 5000)) and not map.contains(Vector2(-1, 5000)), "the map knows its edges")


## Every site's grid reference, as the client writes it from the map's
## frame, is the one the Rust side wrote.
func _check_grid_refs(map: MapData) -> void:
	var wrong := 0
	for site: Dictionary in map.sites:
		var at := map.to_map(site.point)
		var ref := GridRef.of(map.frame, at.x, at.y)
		if ref != site.grid:
			wrong += 1
			_check(false, "%s is at %s, not %s" % [site.name, site.grid, ref])
	_check(wrong == 0, "every site's grid reference matches")
	_check(GridRef.of(map.frame, -50000.0, 0.0) == "", "a place off the frame's squares has no grid reference")


## Every kind of road, watercourse and barrier on the map has a look.
func _check_styles(map: MapData) -> void:
	for road: Dictionary in map.roads:
		_check(MapStyle.ROADS.has(road.kind), "roads of kind %s have a look" % road.kind)
		_check(road.kind in MapStyle.ROAD_ORDER, "roads of kind %s have a place in the order" % road.kind)
	for water: Dictionary in map.watercourses:
		_check(MapStyle.WATER.has(water.kind), "watercourses of kind %s have a look" % water.kind)
	for barrier: Dictionary in map.barriers:
		_check(MapStyle.BARRIERS.has(barrier.kind), "barriers of kind %s have a look" % barrier.kind)
	for site: Dictionary in map.sites:
		_check(MapStyle.SITES.has(site.tier), "sites of tier %s have a look" % site.tier)


func _check_missing_maps() -> void:
	var nowhere := MapData.find("Nowhere")
	_check(nowhere.error.contains("Nowhere"), "a map the client lacks says so: %s" % nowhere.error)
	var empty := MapData.load_folder("res://tests/no-such-map")
	_check(empty.error != "", "a folder with no map says so")


## The main screen opens on the whole map, zooms in around a point and
## pans, without errors.
func _check_main_screen() -> void:
	# Without a window, the screen is as big as the client's window would be.
	root.size = Vector2i(1600, 900)
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	root.add_child(main)
	for i in 3:
		await process_frame
	var camera: MapCamera = main.get_node("MapCamera")
	var view: MapView = main.get_node("MapView")
	var start := camera.px_per_m()
	_check(start > 0.0 and is_equal_approx(start, camera.least_zoom()), "the screen opens on the whole map")
	var town := Vector2(5745.0, 10000.0 - 4735.0)
	var town_on_screen := camera.world_to_screen(town)
	# Zoom in to a metre a pixel, around the town.
	camera.zoom_at(town_on_screen, 1.0 / start)
	# The zoom glides; give it a second.
	await create_timer(1.0).timeout
	_check(is_equal_approx(camera.px_per_m(), 1.0), "the view zooms in: %f" % camera.px_per_m())
	_check(camera.world_to_screen(town).distance_to(town_on_screen) < 1.0, "the point under the pointer stays put")
	_check((view.get_node("BuildingEdges") as Node2D).visible, "close up, buildings have outlines")
	camera.position += Vector2(200.0, 0.0)
	camera.show_all()
	await process_frame
	_check(is_equal_approx(camera.px_per_m(), start), "Home shows the whole map again")
	_check(not (view.get_node("BuildingEdges") as Node2D).visible, "far off, buildings have no outlines")
	main.queue_free()
	await process_frame


func _on_frame() -> void:
	if _finished:
		return
	if _watch.script_failed:
		_failures.append("a script failed, so the checks stopped")
		_finish()
	elif Time.get_ticks_msec() > TIME_LIMIT * 1000.0:
		_failures.append("the checks took longer than %d seconds" % TIME_LIMIT)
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
