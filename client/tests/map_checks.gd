# SPDX-License-Identifier: AGPL-3.0-or-later
## Checks of the map: the client reads the map's files, works out from
## them what the Rust side wrote, and its main screen shows the map, zooms
## and pans.
extends RefCounted

const Tools := preload("res://tests/tools.gd")

var check: Callable


func _init(check_with: Callable) -> void:
	check = check_with


## The checks that read the map.
func run(map: MapData) -> void:
	_check_map(map)
	_check_grid_refs(map)
	_check_styles(map)


func _check_map(map: MapData) -> void:
	check.call(map.map_name == "Sejny", "the map is Sejny, not %s" % map.map_name)
	check.call(map.width_m == 10000.0 and map.height_m == 10000.0, "the map is 10 km square")
	var cells := int(map.width_m / map.cell_m)
	check.call(map.cover.get_width() == cells, "the cover has a pixel a cell")
	check.call(map.relief.get_size() == map.cover.get_size(), "the relief matches the cover")
	check.call(map.buildings.get_surface_count() == 1, "the buildings make one mesh")
	check.call(not map.building_edges.is_empty(), "the buildings have outlines")
	check.call(map.sites.size() == 64, "the map has 64 sites, not %d" % map.sites.size())
	check.call(map.eastings.size() == 11 and map.northings.size() == 11, "the grid has 11 lines each way")
	var corner := map.to_world(0.0, 0.0)
	check.call(corner == Vector2(0.0, map.height_m), "the south-west corner is at the bottom left")
	check.call(map.to_map(map.to_world(1234.5, 678.9)).is_equal_approx(Vector2(1234.5, 678.9)), "places go to the plane and back")
	check.call(map.contains(Vector2(5000, 5000)) and not map.contains(Vector2(-1, 5000)), "the map knows its edges")


## Every site's grid reference, as the client writes it from the map's
## frame, is the one the Rust side wrote.
func _check_grid_refs(map: MapData) -> void:
	var wrong := 0
	for site: Dictionary in map.sites:
		var at := map.to_map(site.point)
		var ref := GridRef.of(map.frame, at.x, at.y)
		if ref != site.grid:
			wrong += 1
			check.call(false, "%s is at %s, not %s" % [site.name, site.grid, ref])
	check.call(wrong == 0, "every site's grid reference matches")
	check.call(GridRef.of(map.frame, -50000.0, 0.0) == "", "a place off the frame's squares has no grid reference")


## Every kind of road, watercourse and barrier on the map has a look.
func _check_styles(map: MapData) -> void:
	for road: Dictionary in map.roads:
		check.call(MapStyle.ROADS.has(road.kind), "roads of kind %s have a look" % road.kind)
		check.call(road.kind in MapStyle.ROAD_ORDER, "roads of kind %s have a place in the order" % road.kind)
	for water: Dictionary in map.watercourses:
		check.call(MapStyle.WATER.has(water.kind), "watercourses of kind %s have a look" % water.kind)
	for barrier: Dictionary in map.barriers:
		check.call(MapStyle.BARRIERS.has(barrier.kind), "barriers of kind %s have a look" % barrier.kind)
	for site: Dictionary in map.sites:
		check.call(MapStyle.SITES.has(site.tier), "sites of tier %s have a look" % site.tier)


func check_missing_maps() -> void:
	var nowhere := MapData.find("Nowhere")
	check.call(nowhere.error.contains("Nowhere"), "a map the client lacks says so: %s" % nowhere.error)
	var empty := MapData.load_folder("res://tests/no-such-map")
	check.call(empty.error != "", "a folder with no map says so")


## The main screen opens on the whole map, under the first screen, zooms
## in around a point and pans, without errors.
func check_main_screen(tree: SceneTree) -> void:
	# Without a window, the screen is as big as the client's window would be.
	tree.root.size = Vector2i(1600, 900)
	var main: Node = (load("res://main.tscn") as PackedScene).instantiate()
	main.set("kept_in", Tools.folder("map"))
	tree.root.add_child(main)
	for i in 3:
		await tree.process_frame
	var camera: MapCamera = main.get_node("MapCamera")
	var view: MapView = main.get_node("MapView")
	var overlay: MapOverlay = main.get_node("Screen/MapOverlay")
	var start := camera.px_per_m()
	var map_middle := camera.map_size / 2.0
	check.call(start > 0.0 and is_equal_approx(start, camera.least_zoom()), "the screen opens on the whole map")
	var town := Vector2(5745.0, 10000.0 - 4735.0)
	var town_on_screen := camera.world_to_screen(town)
	# Zoom in to a metre a pixel, around the town.
	camera.zoom_at(town_on_screen, 1.0 / start)
	# The zoom glides; give it a second.
	await tree.create_timer(1.0).timeout
	check.call(is_equal_approx(camera.px_per_m(), 1.0), "the view zooms in: %f" % camera.px_per_m())
	check.call(camera.world_to_screen(town).distance_to(town_on_screen) < 1.0, "the point under the pointer stays put")
	check.call((view.get_node("BuildingEdges") as Node2D).visible, "close up, buildings have outlines")
	camera.position += Vector2(200.0, 0.0)
	camera.show_all()
	await tree.process_frame
	check.call(is_equal_approx(camera.px_per_m(), start), "Home shows the whole map again")
	check.call(camera.world_to_screen(map_middle).distance_to(camera.clear_rect().get_center()) < 1.0, "and puts it in the middle")
	var foot := camera.world_to_screen(camera.map_size).y
	check.call(foot <= camera.visible_rect().end.y - overlay.corner_height(), "above the map's credit: %s" % foot)
	check.call(not (view.get_node("BuildingEdges") as Node2D).visible, "far off, buildings have no outlines")
	# It opens on the first screen; the map alone leaves room for the bar
	# across the top.
	var join: JoinScreen = main.get_node("Screen/JoinScreen")
	var bar: TopBar = main.get_node("Screen/TopBar")
	check.call(join.visible and not bar.visible, "the screen opens on the first screen, over the map")
	var orders: OrdersPanel = main.get_node("Screen/OrdersPanel")
	var situation: SituationList = main.get_node("Screen/SituationList")
	check.call(not orders.visible and not situation.visible, "out of a world, there are no orders, contacts or alerts")
	join.look_requested.emit()
	await tree.process_frame
	check.call(not join.visible and bar.visible, "the map can be looked at alone")
	check.call(camera.visible_rect().position.y == TopBar.HEIGHT, "the map shows below the bar")
	bar.button_pressed.emit()
	await tree.process_frame
	check.call(join.visible and camera.visible_rect().position.y == 0.0, "the bar's button goes back to the first screen")
	main.queue_free()
	await tree.process_frame
	Tools.clear("user://check-map")
