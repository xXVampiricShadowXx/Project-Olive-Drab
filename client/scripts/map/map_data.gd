# SPDX-License-Identifier: AGPL-3.0-or-later
## A terrain map as the client draws it, read from the files that
## `olive-drab client-map` writes: cover.png, relief.png and map.json.
##
## Places in those files, as in the server's messages, are metres east and
## north of the map's south-west corner. The client draws in metres too,
## with north up, so a place becomes a point on the screen's plane by
## [method to_world]: x stays, and y counts down from the map's north edge.
class_name MapData
extends RefCounted

## The format of map.json this client reads.
const FORMAT := 1
## The folder of maps inside the client's own files.
const BUILT_IN_MAPS := "res://map"

## What went wrong while reading the map, or empty when nothing did.
var error := ""
## The folder the map was read from.
var folder := ""
## The map's name, as a world's snapshot gives it: such as `Sejny`.
var map_name := ""
## Credit for the data the map was built from.
var credit := ""
## Where the map lies on the grid: map.json's `frame`, the same as a
## snapshot's `world.frame`.
var frame := {}
var width_m := 0.0
var height_m := 0.0
## The side of one cell of the cover and the relief, in metres.
var cell_m := 1.0
var cover: ImageTexture
var relief: ImageTexture
## The relief's value on flat ground, from 0 to 1.
var relief_flat := 0.7
## The 1 km grid lines: each a dictionary with `at` (metres from the
## west or south edge), `label` and `square_edge`.
var eastings: Array = []
var northings: Array = []
## Every building, filled in one mesh.
var buildings: ArrayMesh
## The buildings' outlines, as pairs of points for draw_multiline.
var building_edges := PackedVector2Array()
## Roads, watercourses, barriers and crossings: each a dictionary of
## map.json's fields, with `line` holding its points on the plane.
var roads: Array = []
var watercourses: Array = []
var barriers: Array = []
var crossings: Array = []
## Names to write on the map: each a dictionary with `name`, `kind`,
## `area_m2` for waters, and `point` on the plane.
var waters: Array = []
var places: Array = []
var landmarks: Array = []
## Objectives and protected sites: each with `name`, `kind`, `tier`,
## `grid` and `point` on the plane.
var sites: Array = []


## Every folder that holds a map the client can read: the client's own
## map folder first, which an export carries in its pack, then a `map`
## folder beside the program, for maps added to an exported client.
static func folders() -> Array[String]:
	var found: Array[String] = []
	var roots: Array[String] = [BUILT_IN_MAPS]
	var beside := OS.get_executable_path().get_base_dir().path_join("map")
	if not OS.has_feature("editor") and DirAccess.dir_exists_absolute(beside):
		roots.append(beside)
	for root in roots:
		if not DirAccess.dir_exists_absolute(root):
			continue
		for sub in DirAccess.get_directories_at(root):
			var path := root.path_join(sub)
			if FileAccess.file_exists(path.path_join("map.json")):
				found.append(path)
	return found


## The map of this name, such as `Sejny`, from the first folder that holds
## it; or, for an empty name, the first map found. On failure, [member
## error] says why.
static func find(wanted: String) -> MapData:
	var found := folders()
	if found.is_empty():
		var none := MapData.new()
		none.error = (
			"The client has no map yet. From the repository's top folder, run: "
			+ "cargo run -p olive-drab -- client-map"
		)
		return none
	var last: MapData
	for path in found:
		last = load_folder(path)
		if last.error == "" and (wanted == "" or last.map_name == wanted):
			return last
	if wanted != "" and last.error == "":
		last.error = "The client has no map of %s." % wanted
	return last


## Reads the map in a folder. On failure, [member error] says why.
static func load_folder(path: String) -> MapData:
	var map := MapData.new()
	map.folder = path
	map._read(path)
	return map


func _read(path: String) -> void:
	var json_path := path.path_join("map.json")
	if not FileAccess.file_exists(json_path):
		error = "There is no map at %s." % path
		return
	var data: Variant = JSON.parse_string(FileAccess.get_file_as_string(json_path))
	if typeof(data) != TYPE_DICTIONARY:
		error = "%s is not a map file the client can read." % json_path
		return
	var file: Dictionary = data
	if int(file.get("format", 0)) != FORMAT:
		error = (
			"%s is in format %s, and this client reads format %d. Write it again with the olive-drab of this client's version."
			% [json_path, file.get("format", "?"), FORMAT]
		)
		return
	map_name = str(file.get("name", ""))
	credit = str(file.get("credit", ""))
	frame = file.get("frame", {})
	width_m = float(frame.get("width_m", 0))
	height_m = float(frame.get("height_m", 0))
	cell_m = float(file.get("cell_m", 1))
	cover = _texture(path.path_join(str(file.get("cover", ""))))
	var relief_file: Dictionary = file.get("relief", {})
	relief = _texture(path.path_join(str(relief_file.get("file", ""))))
	relief_flat = float(relief_file.get("flat", 180)) / 255.0
	if cover == null or relief == null:
		return
	var grid: Dictionary = file.get("grid", {})
	eastings = grid.get("eastings", [])
	northings = grid.get("northings", [])
	_read_buildings(file.get("buildings", {}))
	roads = _lines(file.get("roads", []))
	watercourses = _lines(file.get("watercourses", []))
	barriers = _lines(file.get("barriers", []))
	crossings = _lines(file.get("crossings", []))
	waters = _points(file.get("waters", []))
	places = _points(file.get("places", []))
	landmarks = _points(file.get("landmarks", []))
	sites = _points(file.get("sites", []))


## An image file as a texture, with mipmaps for when the map is far off.
func _texture(path: String) -> ImageTexture:
	if not FileAccess.file_exists(path):
		error = "The map's image %s is missing." % path
		return null
	var image := Image.new()
	if image.load_png_from_buffer(FileAccess.get_file_as_bytes(path)) != OK:
		error = "The map's image %s does not read as a PNG image." % path
		return null
	image.generate_mipmaps()
	return ImageTexture.create_from_image(image)


## A place in metres east and north of the map's south-west corner, as a
## point on the plane the client draws on.
func to_world(x: float, y: float) -> Vector2:
	return Vector2(x, height_m - y)


## A point on the plane, as metres east and north of the map's south-west
## corner.
func to_map(point: Vector2) -> Vector2:
	return Vector2(point.x, height_m - point.y)


## True when a point on the plane lies on the map.
func contains(point: Vector2) -> bool:
	return point.x >= 0.0 and point.y >= 0.0 and point.x < width_m and point.y < height_m


## Points given as x, y one after the other, as points on the plane.
func _line(flat: Array) -> PackedVector2Array:
	var out := PackedVector2Array()
	@warning_ignore("integer_division")
	out.resize(flat.size() / 2)
	for i in out.size():
		out[i] = to_world(flat[2 * i], flat[2 * i + 1])
	return out


func _lines(items: Array) -> Array:
	for item: Dictionary in items:
		item["line"] = _line(item.get("points", []))
		item.erase("points")
	return items


func _points(items: Array) -> Array:
	for item: Dictionary in items:
		var at: Array = item.get("at", [0, 0])
		item["point"] = to_world(at[0], at[1])
	return items


func _read_buildings(file: Dictionary) -> void:
	var vertices := _line(file.get("vertices", []))
	var triangles := PackedInt32Array(file.get("triangles", []))
	buildings = ArrayMesh.new()
	if not triangles.is_empty():
		var arrays := []
		arrays.resize(Mesh.ARRAY_MAX)
		arrays[Mesh.ARRAY_VERTEX] = vertices
		arrays[Mesh.ARRAY_INDEX] = triangles
		buildings.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	for ring: Array in file.get("rings", []):
		var first := int(ring[0])
		var count := int(ring[1])
		for i in count:
			building_edges.append(vertices[first + i])
			building_edges.append(vertices[first + (i + 1) % count])
