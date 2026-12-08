# SPDX-License-Identifier: AGPL-3.0-or-later
## The client's main screen. For now it shows the map, to look around:
## drag to pan; zoom with the mouse wheel, a touchpad's pinch, or + and -;
## the arrow keys pan too, and Home shows the whole map again. Pointing at
## an objective or a protected site says what it is.
##
## Later pieces connect it to a world and draw what a side knows over the
## map.
extends Node2D

@onready var _view: MapView = $MapView
@onready var _camera: MapCamera = $MapCamera
@onready var _overlay: MapOverlay = $Screen/MapOverlay
@onready var _message: Label = $Screen/Message


func _ready() -> void:
	var map := MapData.find("")
	if map.error != "":
		_show_message(map.error)
		return
	get_window().title = "Olive Drab: %s" % map.map_name
	_view.setup(map)
	_camera.frame_map(Vector2(map.width_m, map.height_m))
	_camera.make_current()
	_overlay.setup(map, _camera)
	_camera.view_changed.connect(_on_view_changed)
	_on_view_changed()


func _on_view_changed() -> void:
	_view.show_scale(_camera.px_per_m())


## Says what went wrong in the middle of the screen, and on the console.
func _show_message(text: String) -> void:
	printerr(text)
	_message.text = text
	_message.visible = true
