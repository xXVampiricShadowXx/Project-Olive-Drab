# SPDX-License-Identifier: AGPL-3.0-or-later
## The map, drawn on a plane in metres with north up: the ground, then the
## buildings, water, barriers, roads and bridges, and the 1 km grid. Each
## layer is drawn once; the lines' widths change only when the scale moves
## into another band, and barriers, ditches and building outlines show
## only close up.
class_name MapView
extends Node2D

## How close the map must be, in screen pixels to a metre, for building
## outlines and barriers to show.
const OUTLINES_FROM := 0.6
const BARRIERS_FROM := 0.35

var map: MapData
var _ground: Sprite2D
var _buildings: MeshInstance2D
var _lines: Array[MapLayer] = []
var _edges: MapLayer
var _barriers: MapLayer


## Builds the layers for a map.
func setup(map_data: MapData) -> void:
	map = map_data
	_ground = Sprite2D.new()
	_ground.name = "Ground"
	_ground.texture = map.cover
	_ground.centered = false
	_ground.scale = Vector2(map.cell_m, map.cell_m)
	_ground.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	var shading := ShaderMaterial.new()
	shading.shader = preload("res://shaders/ground.gdshader")
	shading.set_shader_parameter("relief", map.relief)
	shading.set_shader_parameter("flat_level", map.relief_flat)
	_ground.material = shading
	add_child(_ground)

	_buildings = MeshInstance2D.new()
	_buildings.name = "Buildings"
	_buildings.mesh = map.buildings
	_buildings.modulate = MapStyle.BUILDING
	add_child(_buildings)

	_edges = _layer("BuildingEdges", MapLayer.Kind.BUILDING_EDGES)
	_lines.append(_layer("Water", MapLayer.Kind.WATER))
	_barriers = _layer("Barriers", MapLayer.Kind.BARRIERS)
	_lines.append(_barriers)
	_lines.append(_layer("Roads", MapLayer.Kind.ROADS))
	_lines.append(_layer("Grid", MapLayer.Kind.GRID))
	_lines.append(_edges)


func _layer(layer_name: String, kind: MapLayer.Kind) -> MapLayer:
	var layer := MapLayer.new()
	layer.name = layer_name
	layer.setup(kind, map)
	add_child(layer)
	return layer


## Shows the map at a scale, in screen pixels to a metre.
func show_scale(px_per_m: float) -> void:
	_edges.visible = px_per_m >= OUTLINES_FROM
	_barriers.visible = px_per_m >= BARRIERS_FROM
	for layer in _lines:
		if layer.visible:
			layer.show_scale(px_per_m)
