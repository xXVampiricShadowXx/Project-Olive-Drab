# SPDX-License-Identifier: AGPL-3.0-or-later
## A small panel of text by the pointer, saying what is under it: its
## first line in white, the rest a little dimmer.
class_name Tip
extends RefCounted

const FONT_SIZE := 15
const LINE_PX := FONT_SIZE + 6.0

static var _box: StyleBoxFlat


## Draws the panel on `canvas`, beside `pointer`, kept inside `area`.
static func draw(canvas: CanvasItem, font: Font, pointer: Vector2, area: Rect2, lines: PackedStringArray) -> void:
	if lines.is_empty():
		return
	if _box == null:
		_box = StyleBoxFlat.new()
		_box.bg_color = Color(0.1, 0.11, 0.1, 0.92)
		_box.set_corner_radius_all(4)
		_box.set_content_margin_all(8)
	var width := 0.0
	for line in lines:
		width = maxf(width, font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, FONT_SIZE).x)
	var box := Rect2(pointer + Vector2(16, 12), Vector2(width + 16.0, LINE_PX * lines.size() + 12.0))
	if box.end.x > area.end.x:
		box.position.x = pointer.x - box.size.x - 12.0
	if box.end.y > area.end.y:
		box.position.y = pointer.y - box.size.y - 8.0
	# The pointer may be beside the area, over a panel.
	var room := area.grow(-4.0)
	box.position = box.position.clamp(room.position, (room.end - box.size).max(room.position))
	canvas.draw_style_box(_box, box)
	for i in lines.size():
		var colour := Color.WHITE if i == 0 else Color(0.85, 0.85, 0.8)
		var at := box.position + Vector2(8.0, 6.0 + FONT_SIZE + i * LINE_PX)
		canvas.draw_string(font, at, lines[i], HORIZONTAL_ALIGNMENT_LEFT, -1, FONT_SIZE, colour)
