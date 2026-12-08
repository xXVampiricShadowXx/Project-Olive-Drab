# SPDX-License-Identifier: AGPL-3.0-or-later
## What is written over the map at the same size whatever the zoom: the
## grid's labels along the edges of the screen, the names of places and
## lakes, the objectives' and protected sites' markers, the grid reference
## under the pointer, a scale bar and the map's credit. Pointing at a
## marker shows what it is.
##
## It draws in screen pixels, afresh each time the view moves.
class_name MapOverlay
extends Control

## Room kept clear along the screen's edges for the grid's labels.
const EDGE_PX := 18.0
## How near the pointer must be to a marker to point at it.
const HOVER_PX := 10.0
## The height of the bottom corners, which hold the scale bar and the
## map's credit.
const CORNER_PX := 56.0

var map: MapData
var camera: MapCamera
## The site under the pointer: its entry in [member MapData.sites], or
## empty.
var hovered := {}
## Where the pointer is on the screen, or off it.
var _pointer := Vector2(-1, -1)
## Whether the view moved since the overlay last looked under the pointer.
var _view_moved := false
var _tip_box := StyleBoxFlat.new()


func _ready() -> void:
	mouse_filter = MOUSE_FILTER_IGNORE
	set_anchors_preset(PRESET_FULL_RECT)
	_tip_box.bg_color = Color(0.1, 0.11, 0.1, 0.92)
	_tip_box.set_corner_radius_all(4)
	_tip_box.set_content_margin_all(8)


func setup(map_data: MapData, map_camera: MapCamera) -> void:
	map = map_data
	camera = map_camera
	camera.view_changed.connect(_on_view_changed)
	queue_redraw()


func _on_view_changed() -> void:
	_view_moved = true
	queue_redraw()


func _process(_delta: float) -> void:
	if map == null:
		return
	# Look again under the pointer when it moved, or the map moved under it.
	var pointer := get_local_mouse_position()
	if pointer == _pointer and not _view_moved:
		return
	_pointer = pointer
	_view_moved = false
	hovered = _site_at(pointer)
	queue_redraw()


## The site whose marker is under a point of the screen, or empty.
func _site_at(screen: Vector2) -> Dictionary:
	var best := {}
	var nearest := HOVER_PX
	for site: Dictionary in map.sites:
		var d := camera.world_to_screen(site.point).distance_to(screen)
		if d <= nearest:
			nearest = d
			best = site
	return best


func _draw() -> void:
	if map == null or camera == null:
		return
	var font := get_theme_default_font()
	var px_per_km := camera.px_per_m() * 1000.0
	# Names over the markers, so that the town's name reads among its
	# objectives.
	_draw_sites()
	_draw_names(font, px_per_km)
	_draw_grid_labels(font)
	_draw_corner(font)
	if not hovered.is_empty():
		_draw_tip(font, _describe(hovered))


func _screen(point: Vector2) -> Vector2:
	return camera.world_to_screen(point)


func _on_screen(screen: Vector2, margin := 0.0) -> bool:
	return Rect2(Vector2.ZERO, size).grow(margin).has_point(screen)


## Writes text centred on a point, over a white halo.
func _label(font: Font, at: Vector2, text: String, font_size: int, colour: Color) -> void:
	var width := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x
	var origin := at - Vector2(width / 2.0, -font_size * 0.35)
	draw_string_outline(font, origin, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, MapStyle.HALO_PX, MapStyle.HALO)
	draw_string(font, origin, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, colour)


func _draw_names(font: Font, px_per_km: float) -> void:
	for water: Dictionary in map.waters:
		if water.kind != "lake":
			continue
		var big: bool = water.get("area_m2", 0) >= MapStyle.BIG_LAKE_M2
		if not big and px_per_km < MapStyle.SMALL_LAKE_PX_PER_KM:
			continue
		var at := _screen(water.point)
		if _on_screen(at, 50.0):
			_label(font, at, water.name, 14, MapStyle.WATER_LABEL)
	for place: Dictionary in map.places:
		var look: Array = MapStyle.PLACES.get(place.kind, MapStyle.PLACES["settlement"])
		if px_per_km < look[2]:
			continue
		# A little above its point, clear of the markers there.
		var at := _screen(place.point) - Vector2(0.0, look[0] * 0.6)
		if _on_screen(at, 100.0):
			_label(font, at, place.name, look[0], look[1])


func _draw_sites() -> void:
	# Protected sites first, under the objectives, and higher tiers last,
	# on top.
	for tier in ["protected", "tertiary", "secondary", "primary"]:
		var look := MapStyle.site(tier)
		var r: float = MapStyle.SITE_RADIUS[tier]
		for site: Dictionary in map.sites:
			if site.tier != tier:
				continue
			var at := _screen(site.point)
			if not _on_screen(at, r):
				continue
			var grow := 2.0 if is_same(site, hovered) else 0.0
			if tier == "protected":
				var box := Rect2(at - Vector2(r, r), Vector2(2 * r, 2 * r)).grow(grow)
				draw_rect(box.grow(1.5), Color.WHITE)
				draw_rect(box, look[0])
			else:
				draw_circle(at, r + grow + 1.5, Color.WHITE, true, -1.0, true)
				draw_circle(at, r + grow, look[0], true, -1.0, true)


## The grid's kilometre labels, along each edge of the map, or of the
## screen where the map runs off it.
func _draw_grid_labels(font: Font) -> void:
	var font_size := 12
	var north_west := _screen(Vector2.ZERO)
	var south_east := _screen(Vector2(map.width_m, map.height_m))
	var top := maxf(EDGE_PX / 2.0 + 1.0, north_west.y - 10.0)
	var bottom := minf(size.y - EDGE_PX / 2.0 - 1.0, south_east.y + 10.0)
	# Far enough out that the corners' labels miss each other.
	var left := maxf(EDGE_PX / 2.0 + 4.0, north_west.x - 22.0)
	var right := minf(size.x - EDGE_PX / 2.0 - 4.0, south_east.x + 22.0)
	for line: Dictionary in map.eastings:
		var x := _screen(Vector2(line.at, 0.0)).x
		if x < EDGE_PX or x > size.x - EDGE_PX:
			continue
		for y in [top, bottom]:
			_label(font, Vector2(x, y), line.label, font_size, MapStyle.GRID_LABEL)
	for line: Dictionary in map.northings:
		var y := _screen(Vector2(0.0, map.height_m - float(line.at))).y
		if y < EDGE_PX or y > size.y - EDGE_PX:
			continue
		# Not under the scale bar or the credit, along the screen's edge.
		var in_corner := y > size.y - CORNER_PX
		if not (in_corner and left < EDGE_PX):
			_label(font, Vector2(left, y), line.label, font_size, MapStyle.GRID_LABEL)
		if not (in_corner and right > size.x - EDGE_PX):
			_label(font, Vector2(right, y), line.label, font_size, MapStyle.GRID_LABEL)


## The bottom corners: the grid reference under the pointer and a scale
## bar on the left, the map's credit on the right.
func _draw_corner(font: Font) -> void:
	var left := Vector2(EDGE_PX + 10.0, size.y - EDGE_PX - 10.0)
	# The scale bar: the longest round distance under 160 pixels.
	var m_per_px := 1.0 / camera.px_per_m()
	var length_m := 1.0
	for candidate in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0]:
		if candidate / m_per_px <= 160.0:
			length_m = candidate
	var bar := length_m / m_per_px
	var text := ("%d km" % int(length_m / 1000.0)) if length_m >= 1000.0 else ("%d m" % int(length_m))
	draw_rect(Rect2(left + Vector2(-4, -26), Vector2(bar + 60.0, 30)), Color(1, 1, 1, 0.75))
	draw_rect(Rect2(left + Vector2(0, -6), Vector2(bar, 4)), Color("#222222"))
	draw_string(font, left + Vector2(bar + 6.0, 0), text, HORIZONTAL_ALIGNMENT_LEFT, -1, 12, Color("#222222"))
	var pointer := camera.screen_to_world(_pointer)
	if _on_screen(_pointer) and map.contains(pointer):
		var on_map := map.to_map(pointer)
		var ref := GridRef.of(map.frame, on_map.x, on_map.y)
		draw_string(font, left + Vector2(0, -12), ref, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color("#111111"))
	# The credit, a line for each source, against the right edge.
	var credit := ("Map: %s" % map.credit).split("; ")
	var credit_size := 10
	var line_height := credit_size + 4.0
	var width := 0.0
	for line in credit:
		width = maxf(width, font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, credit_size).x)
	var right := size.x - EDGE_PX - 6.0
	var base := size.y - EDGE_PX - 6.0 - line_height * (credit.size() - 1)
	var box := Rect2(right - width - 4.0, base - 12.0, width + 8.0, line_height * credit.size() + 2.0)
	draw_rect(box, Color(1, 1, 1, 0.7))
	for i in credit.size():
		draw_string(
			font,
			Vector2(right - width, base + i * line_height),
			credit[i],
			HORIZONTAL_ALIGNMENT_RIGHT,
			width,
			credit_size,
			Color("#333333")
		)


## What a site is, in a few lines.
func _describe(site: Dictionary) -> PackedStringArray:
	var tier: String = site.tier
	var what := "protected site" if tier == "protected" else "%s objective" % tier
	return PackedStringArray([site.name, "%s, %s" % [site.kind, what], site.grid])


## A small panel of text by the pointer.
func _draw_tip(font: Font, lines: PackedStringArray) -> void:
	var font_size := 13
	var line_height := font_size + 5.0
	var width := 0.0
	for line in lines:
		width = maxf(width, font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x)
	var box := Rect2(_pointer + Vector2(16, 12), Vector2(width + 16.0, line_height * lines.size() + 12.0))
	if box.end.x > size.x:
		box.position.x = _pointer.x - box.size.x - 12.0
	if box.end.y > size.y:
		box.position.y = _pointer.y - box.size.y - 8.0
	draw_style_box(_tip_box, box)
	for i in lines.size():
		var colour := Color.WHITE if i == 0 else Color(0.85, 0.85, 0.8)
		var at := box.position + Vector2(8.0, 6.0 + font_size + i * line_height)
		draw_string(font, at, lines[i], HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, colour)
