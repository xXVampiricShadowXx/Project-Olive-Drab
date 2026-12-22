# SPDX-License-Identifier: AGPL-3.0-or-later
## A row of small squares that shows how many steps a unit has left of
## something, such as its strength: the filled ones it has, the empty ones
## it has lost or not gained yet.
class_name StepMarks
extends Control

const SIZE_PX := 10.0
const GAP_PX := 3.0

var _of := 0
var _filled := 0
var _colour := Look.TEXT


## Shows `filled` squares of `of`.
func show_steps(filled: int, of: int, colour: Color) -> void:
	if filled == _filled and of == _of and colour == _colour:
		return
	_filled = filled
	_of = of
	_colour = colour
	custom_minimum_size = Vector2(of * (SIZE_PX + GAP_PX) - GAP_PX, SIZE_PX)
	queue_redraw()


func _draw() -> void:
	for i in _of:
		var box := Rect2(Vector2(i * (SIZE_PX + GAP_PX), (size.y - SIZE_PX) / 2.0), Vector2(SIZE_PX, SIZE_PX))
		if i < _filled:
			draw_rect(box, _colour)
		else:
			draw_rect(box.grow(-0.5), Color(Look.DIM, 0.6), false, 1.0)
