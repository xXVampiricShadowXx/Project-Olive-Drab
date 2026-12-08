# SPDX-License-Identifier: AGPL-3.0-or-later
## One layer of the map's lines: water, barriers, roads and bridges,
## building outlines, or the grid. It draws them once, and again only when
## the map's scale moves into another band, so that its lines keep a width
## that shows at every scale without being drawn afresh each frame.
class_name MapLayer
extends Node2D

enum Kind { WATER, BARRIERS, ROADS, BUILDING_EDGES, GRID }

## How much the scale changes from one band to the next.
const BAND_STEP := 1.25

var kind: Kind
var map: MapData
## Screen pixels to a metre that the widths are worked out for: the
## bottom of the current band.
var px_per_m := 0.0

## The map's lines, sorted for drawing: kind name to a list of
## [line, width in metres].
var _by_kind := {}
## Crossings: bridges and footbridges as lines, fords as points.
var _bridges: Array = []
var _footbridges: Array = []
var _fords: Array[Vector2] = []


func setup(layer_kind: Kind, map_data: MapData) -> void:
	kind = layer_kind
	map = map_data
	match kind:
		Kind.WATER:
			_sort(map.watercourses)
		Kind.BARRIERS:
			_sort(map.barriers)
		Kind.ROADS:
			_sort(map.roads)
			for crossing: Dictionary in map.crossings:
				var line: PackedVector2Array = crossing.line
				if crossing.kind == "ford" or line.size() < 2:
					_fords.append(_middle(line))
				elif crossing.kind == "footbridge":
					_footbridges.append(line)
				else:
					_bridges.append(line)


## Draws the layer for a scale, in screen pixels to a metre, if it falls
## in another band than the one it is drawn for.
func show_scale(scale_px_per_m: float) -> void:
	var band := pow(BAND_STEP, floorf(log(scale_px_per_m) / log(BAND_STEP)))
	if not is_equal_approx(band, px_per_m):
		px_per_m = band
		queue_redraw()


## Sorts lines by kind, each with its width on the ground: the map's, or
## the usual width of its kind where the map gives none.
func _sort(items: Array) -> void:
	for item: Dictionary in items:
		var line_kind: String = item.kind
		var usual := 0.0
		match kind:
			Kind.WATER:
				usual = MapStyle.water(line_kind)[1]
			Kind.ROADS:
				usual = MapStyle.road(line_kind)[2]
		var width_m: float = item.get("width_m", usual)
		if not _by_kind.has(line_kind):
			_by_kind[line_kind] = []
		_by_kind[line_kind].append([item.line, width_m])


func _middle(line: PackedVector2Array) -> Vector2:
	var sum := Vector2.ZERO
	for p in line:
		sum += p
	return sum / maxf(1.0, line.size())


## A width in metres for a line that is `width_m` wide on the ground and
## must show at least `least_px` wide on the screen.
func _width(width_m: float, least_px: float) -> float:
	return maxf(width_m, least_px / px_per_m)


func _draw() -> void:
	if map == null or px_per_m <= 0.0:
		return
	match kind:
		Kind.WATER:
			_draw_water()
		Kind.BARRIERS:
			_draw_barriers()
		Kind.ROADS:
			_draw_roads()
		Kind.BUILDING_EDGES:
			draw_multiline(map.building_edges, MapStyle.BUILDING_EDGE, -1.0)
		Kind.GRID:
			_draw_grid()


func _draw_water() -> void:
	for water_kind: String in MapStyle.WATER_ORDER:
		if water_kind == "ditch" and px_per_m < MapStyle.DITCHES_FROM:
			continue
		var look := MapStyle.water(water_kind)
		for item: Array in _by_kind.get(water_kind, []):
			draw_polyline(item[0], look[0], _width(item[1], look[2]), true)


func _draw_barriers() -> void:
	for barrier_kind: String in _by_kind:
		var look := MapStyle.barrier(barrier_kind)
		for item: Array in _by_kind[barrier_kind]:
			draw_polyline(item[0], look[0], look[1] / px_per_m)


func _draw_roads() -> void:
	var casing := 2.0 * MapStyle.CASING_PX / px_per_m
	# Tracks and paths, under the roads.
	for road_kind: String in MapStyle.ROAD_ORDER:
		var look := MapStyle.road(road_kind)
		if look[0].a > 0.0:
			continue
		for item: Array in _by_kind.get(road_kind, []):
			var width := _width(item[1], look[3])
			if road_kind in MapStyle.DASHED:
				_dashed(item[0], look[1], width)
			else:
				draw_polyline(item[0], look[1], width, true)
	# The roads' casings, then the bridges' decks over them, then the
	# roads themselves, so a road runs on over its bridge.
	for road_kind: String in MapStyle.ROAD_ORDER:
		var look := MapStyle.road(road_kind)
		if look[0].a == 0.0:
			continue
		for item: Array in _by_kind.get(road_kind, []):
			draw_polyline(item[0], look[0], _width(item[1], look[3]) + casing, true)
	var deck := 2.0 * MapStyle.BRIDGE_PX / px_per_m
	for line: PackedVector2Array in _bridges:
		draw_polyline(line, MapStyle.BRIDGE, _width(8.0, 4.0) + deck)
	for line: PackedVector2Array in _footbridges:
		draw_polyline(line, MapStyle.BRIDGE, _width(2.0, 1.4) + deck)
	for road_kind: String in MapStyle.ROAD_ORDER:
		var look := MapStyle.road(road_kind)
		if look[0].a == 0.0:
			continue
		for item: Array in _by_kind.get(road_kind, []):
			draw_polyline(item[0], look[1], _width(item[1], look[3]), true)
	for line: PackedVector2Array in _footbridges:
		draw_polyline(line, Color.WHITE, _width(1.5, 1.0))
	for point in _fords:
		draw_circle(point, 4.0 / px_per_m, Color.WHITE)
		draw_circle(point, 4.0 / px_per_m, MapStyle.FORD, false, 2.0 / px_per_m, true)


## A line drawn in dashes, each stretch on its own.
func _dashed(line: PackedVector2Array, colour: Color, width: float) -> void:
	var dash := maxf(width * 1.5, 3.0 / px_per_m)
	for i in line.size() - 1:
		draw_dashed_line(line[i], line[i + 1], colour, width, dash)


func _draw_grid() -> void:
	var width := 1.2 / px_per_m
	for line: Dictionary in map.eastings:
		var x: float = line.at
		var edge: bool = line.get("square_edge", false)
		draw_line(
			Vector2(x, 0.0),
			Vector2(x, map.height_m),
			MapStyle.GRID_SQUARE_EDGE if edge else MapStyle.GRID,
			width * (2.5 if edge else 1.0)
		)
	for line: Dictionary in map.northings:
		var y: float = map.height_m - float(line.at)
		var edge: bool = line.get("square_edge", false)
		draw_line(
			Vector2(0.0, y),
			Vector2(map.width_m, y),
			MapStyle.GRID_SQUARE_EDGE if edge else MapStyle.GRID,
			width * (2.5 if edge else 1.0)
		)
