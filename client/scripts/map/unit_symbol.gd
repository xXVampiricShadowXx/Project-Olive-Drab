# SPDX-License-Identifier: AGPL-3.0-or-later
## Units drawn as military map symbols, simplified from NATO's: a unit of
## the seat's own side in a blue rectangle, with what kind of unit it is
## inside; an enemy report in a red diamond, since a side never learns
## what kind of unit it saw.
##
## | Inside | Kind |
## |---|---|
## | a cross | infantry |
## | a cross and an oval | infantry in tracked carriers |
## | a cross, an oval and two wheels | infantry in wheeled carriers |
## | a line across, on two wheels | a truck column |
## | a cross and a wave | infantry with assault boats |
## | an oval | tanks |
## | a hull | a patrol boat |
class_name UnitSymbol
extends RefCounted

## The rectangle's size, and half the diamond's width, in screen pixels.
const WIDTH := 30.0
const HEIGHT := 20.0
const DIAMOND := 13.0
const LINE_PX := 1.2


## The rectangle a unit of the seat's own side is drawn in.
static func friend_box(centre: Vector2) -> Rect2:
	return Rect2(centre - Vector2(WIDTH, HEIGHT) / 2.0, Vector2(WIDTH, HEIGHT))


## Draws a unit of the seat's own side, faded by `alpha`.
static func draw_friend(canvas: CanvasItem, centre: Vector2, kind: String, alpha := 1.0) -> void:
	var box := friend_box(centre)
	var ink := Color(MapStyle.SYMBOL_FRAME, alpha)
	canvas.draw_rect(box, Color(MapStyle.FRIEND_FILL, alpha))
	_draw_kind(canvas, box, kind, ink)
	canvas.draw_rect(box, ink, false, 1.5)


## Draws an enemy report's diamond, with its number inside, faded by
## `alpha`.
static func draw_hostile(canvas: CanvasItem, centre: Vector2, number: String, font: Font, alpha := 1.0) -> void:
	var d := DIAMOND
	var corners := PackedVector2Array([
		centre + Vector2(0, -d), centre + Vector2(d, 0), centre + Vector2(0, d), centre + Vector2(-d, 0)
	])
	canvas.draw_colored_polygon(corners, Color(MapStyle.HOSTILE_FILL, alpha))
	var ring := corners.duplicate()
	ring.append(corners[0])
	canvas.draw_polyline(ring, Color(MapStyle.SYMBOL_FRAME, alpha), 1.5, true)
	if number != "":
		var font_size := 11
		var width := font.get_string_size(number, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
		canvas.draw_string(
			font,
			centre + Vector2(-width / 2.0, font_size * 0.36),
			number,
			HORIZONTAL_ALIGNMENT_LEFT,
			-1,
			font_size,
			Color(MapStyle.SYMBOL_FRAME, alpha)
		)


static func _draw_kind(canvas: CanvasItem, box: Rect2, kind: String, ink: Color) -> void:
	var middle := box.get_center()
	if kind in ["infantry", "infantry-with-boats", "wheeled-carrier", "tracked-carrier"]:
		canvas.draw_line(box.position, box.end, ink, LINE_PX, true)
		canvas.draw_line(Vector2(box.position.x, box.end.y), Vector2(box.end.x, box.position.y), ink, LINE_PX, true)
	match kind:
		"tank", "tracked-carrier":
			canvas.draw_ellipse(middle, box.size.x * 0.3, box.size.y * 0.25, ink, false, LINE_PX, true)
		"wheeled-carrier":
			canvas.draw_ellipse(middle, box.size.x * 0.3, box.size.y * 0.25, ink, false, LINE_PX, true)
			for side in [-1.0, 1.0]:
				canvas.draw_circle(middle + Vector2(side * box.size.x * 0.17, box.size.y * 0.36), 1.6, ink, true, -1.0, true)
		"truck":
			var axle := middle.y + box.size.y * 0.12
			canvas.draw_line(Vector2(box.position.x + box.size.x * 0.22, axle), Vector2(box.end.x - box.size.x * 0.22, axle), ink, LINE_PX, true)
			for side in [-1.0, 1.0]:
				canvas.draw_circle(Vector2(middle.x + side * box.size.x * 0.17, axle + 3.0), 2.0, ink, false, LINE_PX, true)
		"infantry-with-boats":
			var wave := PackedVector2Array()
			for i in 9:
				var x := box.position.x + box.size.x * (0.2 + 0.075 * i)
				wave.append(Vector2(x, box.end.y - 4.0 + (1.5 if i % 2 == 0 else -1.5)))
			canvas.draw_polyline(wave, ink, LINE_PX, true)
		"patrol-boat":
			var w := box.size.x * 0.3
			var h := box.size.y * 0.2
			var hull := PackedVector2Array([
				middle + Vector2(-w, -h), middle + Vector2(w, -h), middle + Vector2(w * 0.6, h),
				middle + Vector2(-w * 0.6, h), middle + Vector2(-w, -h)
			])
			canvas.draw_polyline(hull, ink, LINE_PX, true)
