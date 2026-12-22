# SPDX-License-Identifier: AGPL-3.0-or-later
## What is written over the map at the same size whatever the zoom: the
## grid's labels along the edges of the view, the names of places and
## lakes, the objectives' and protected sites' markers, the grid reference
## under the pointer, a scale bar and the map's credit. Pointing at a
## marker shows what it is.
##
## On the map alone, objectives are coloured by tier. In a world they are
## coloured by who holds them, from the seat's side, and their tier shows
## in their size.
##
## It draws in screen pixels, afresh each time the view moves.
class_name MapOverlay
extends Control

## Room kept clear along the view's edges for the grid's labels.
const EDGE_PX := 18.0
## How near the pointer must be to a marker to point at it.
const HOVER_PX := 10.0
## The height of the bottom corners, which hold the scale bar and the
## map's credit.
const CORNER_PX := 56.0
## The size of the credit's text.
const CREDIT_SIZE := 10

var map: MapData
var camera: MapCamera
## The world, when the client is in one: its objectives and protected
## sites take the place of the map's own, with who holds each.
var world: WorldState
## The objectives and protected sites drawn: each with `name`, `kind`,
## `tier`, `grid`, `point` on the plane, and in a world `objective`, its
## place in the world's list of objectives, or -1 for a protected site.
var sites: Array = []
## The site under the pointer, or empty.
var hovered := {}
## Whether the overlay draws the tip for the site under the pointer. In a
## world, the units' overlay draws every tip, this one's too.
var draws_tips := true
## Where the pointer is on the screen, or off it.
var pointer := Vector2(-1, -1)
## Whether the view moved since the overlay last looked under the pointer.
var _view_moved := false
## The part of the screen the map shows in.
var _area := Rect2()


func _ready() -> void:
	mouse_filter = MOUSE_FILTER_IGNORE
	set_anchors_preset(PRESET_FULL_RECT)


func setup(map_data: MapData, map_camera: MapCamera) -> void:
	map = map_data
	camera = map_camera
	sites = map.sites
	camera.view_changed.connect(_on_view_changed)
	queue_redraw()


## Shows a world's objectives and protected sites, with who holds them;
## or, with null, the map's own again.
func show_world(state: WorldState) -> void:
	world = state
	hovered = {}
	if state == null:
		sites = map.sites
		draws_tips = true
	else:
		sites = []
		var lists := [state.objectives, state.protected]
		for list_index in lists.size():
			var list: Array = lists[list_index]
			for i in list.size():
				var site: Dictionary = list[i]
				var at: Dictionary = site.get("at", {})
				sites.append({
					"name": str(site.get("name", "")),
					"kind": str(site.get("kind", "")),
					"tier": str(site.get("tier", "protected")),
					"grid": str(at.get("grid", "")),
					"point": map.to_world(float(at.get("x", 0)), float(at.get("y", 0))),
					"objective": i if list_index == 0 else -1,
				})
		draws_tips = false
	queue_redraw()


func _on_view_changed() -> void:
	_view_moved = true
	queue_redraw()


func _process(_delta: float) -> void:
	if map == null:
		return
	# Look again under the pointer when it moved, or the map moved under it.
	var now_at := get_local_mouse_position()
	if now_at == pointer and not _view_moved:
		return
	pointer = now_at
	_view_moved = false
	hovered = _site_at(pointer)
	queue_redraw()


## The site whose marker is under a point of the screen, or empty.
func _site_at(screen: Vector2) -> Dictionary:
	if not camera.visible_rect().has_point(screen):
		return {}
	var best := {}
	var nearest := HOVER_PX
	for site: Dictionary in sites:
		var d := camera.world_to_screen(site.point).distance_to(screen)
		if d <= nearest:
			nearest = d
			best = site
	return best


func _draw() -> void:
	if map == null or camera == null:
		return
	_area = camera.visible_rect()
	var font := get_theme_default_font()
	var px_per_km := camera.px_per_m() * 1000.0
	# Where the map ends.
	var north_west := _screen(Vector2.ZERO)
	var south_east := _screen(Vector2(map.width_m, map.height_m))
	draw_rect(Rect2(north_west, south_east - north_west), MapStyle.MAP_EDGE, false, 2.0)
	# Names over the markers, so that the town's name reads among its
	# objectives.
	_draw_sites()
	_draw_names(font, px_per_km)
	_draw_grid_labels(font)
	_draw_corner(font)
	if draws_tips and not hovered.is_empty():
		Tip.draw(self, font, pointer, _area, describe(hovered))


func _screen(point: Vector2) -> Vector2:
	return camera.world_to_screen(point)


func _on_screen(screen: Vector2, margin := 0.0) -> bool:
	return _area.grow(margin).has_point(screen)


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
		var r: float = MapStyle.SITE_RADIUS[tier]
		for site: Dictionary in sites:
			if site.tier != tier:
				continue
			var at := _screen(site.point)
			if not _on_screen(at, r):
				continue
			var grow := 2.0 if is_same(site, hovered) else 0.0
			if tier == "protected":
				var box := Rect2(at - Vector2(r, r), Vector2(2 * r, 2 * r)).grow(grow)
				draw_rect(box.grow(1.5), Color.WHITE)
				draw_rect(box, MapStyle.site(tier)[0])
				continue
			var fill: Color = MapStyle.site(tier)[0]
			var contested := false
			if world != null:
				var hold := world.hold_of(int(site.get("objective", -1)))
				fill = MapStyle.HOLDERS.get(hold.holder, MapStyle.HOLDERS[""])
				contested = hold.contested
			draw_circle(at, r + grow + 1.5, Color.WHITE, true, -1.0, true)
			draw_circle(at, r + grow, fill, true, -1.0, true)
			if contested:
				# A ring of both sides' colours.
				var ring := r + grow + 3.5
				draw_arc(at, ring, 0.0, PI, 16, MapStyle.HOLDERS["own"], 2.5, true)
				draw_arc(at, ring, PI, TAU, 16, MapStyle.HOLDERS["enemy"], 2.5, true)


## The grid's kilometre labels, along each edge of the map, or of the
## view where the map runs off it.
func _draw_grid_labels(font: Font) -> void:
	var font_size := 13
	var north_west := _screen(Vector2.ZERO)
	var south_east := _screen(Vector2(map.width_m, map.height_m))
	var top := maxf(_area.position.y + EDGE_PX / 2.0 + 1.0, north_west.y - 10.0)
	var bottom := minf(_area.end.y - EDGE_PX / 2.0 - 1.0, south_east.y + 10.0)
	# Far enough out that the corners' labels miss each other.
	var left := maxf(_area.position.x + EDGE_PX / 2.0 + 4.0, north_west.x - 22.0)
	var right := minf(_area.end.x - EDGE_PX / 2.0 - 4.0, south_east.x + 22.0)
	for line: Dictionary in map.eastings:
		var x := _screen(Vector2(line.at, 0.0)).x
		if x < _area.position.x + EDGE_PX or x > _area.end.x - EDGE_PX:
			continue
		for y in [top, bottom]:
			_label(font, Vector2(x, y), line.label, font_size, MapStyle.GRID_LABEL)
	for line: Dictionary in map.northings:
		var y := _screen(Vector2(0.0, map.height_m - float(line.at))).y
		if y < _area.position.y + EDGE_PX or y > _area.end.y - EDGE_PX:
			continue
		# Not under the scale bar or the credit, along the view's edge.
		var in_corner := y > _area.end.y - CORNER_PX
		if not (in_corner and left < _area.position.x + EDGE_PX):
			_label(font, Vector2(left, y), line.label, font_size, MapStyle.GRID_LABEL)
		if not (in_corner and right > _area.end.x - EDGE_PX):
			_label(font, Vector2(right, y), line.label, font_size, MapStyle.GRID_LABEL)


## The bottom corners: the grid reference under the pointer and a scale
## bar on the left, the map's credit on the right.
func _draw_corner(font: Font) -> void:
	var left := Vector2(_area.position.x + EDGE_PX + 10.0, _area.end.y - EDGE_PX - 10.0)
	# The scale bar: the longest round distance under 160 pixels.
	var m_per_px := 1.0 / camera.px_per_m()
	var length_m := 1.0
	for candidate in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0]:
		if candidate / m_per_px <= 160.0:
			length_m = candidate
	var bar := length_m / m_per_px
	var text := ("%d km" % int(length_m / 1000.0)) if length_m >= 1000.0 else ("%d m" % int(length_m))
	draw_rect(Rect2(left + Vector2(-6, -30), Vector2(maxf(bar + 60.0, 132.0), 36)), Color(1, 1, 1, 0.8))
	draw_rect(Rect2(left + Vector2(0, -6), Vector2(bar, 4)), Color("#222222"))
	draw_string(font, left + Vector2(bar + 6.0, 0), text, HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color("#222222"))
	var under := camera.screen_to_world(pointer)
	if _on_screen(pointer) and map.contains(under):
		var on_map := map.to_map(under)
		var ref := GridRef.of(map.frame, on_map.x, on_map.y)
		draw_string(font, left + Vector2(0, -12), ref, HORIZONTAL_ALIGNMENT_LEFT, -1, 15, Color("#111111"))
	# The credit, a line for each source, against the right edge.
	var credit := _credit_lines()
	var credit_size := CREDIT_SIZE
	var line_height := CREDIT_SIZE + 4.0
	var width := 0.0
	for line in credit:
		width = maxf(width, font.get_string_size(line, HORIZONTAL_ALIGNMENT_LEFT, -1, credit_size).x)
	var right := _area.end.x - EDGE_PX - 6.0
	var base := _area.end.y - EDGE_PX - 6.0 - line_height * (credit.size() - 1)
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


## How far up from the foot of the screen the map's credit reaches, in
## pixels: panels keep clear of it, so that it stays in sight.
func corner_height() -> float:
	if map == null:
		return 0.0
	return EDGE_PX + 6.0 + (CREDIT_SIZE + 4.0) * (_credit_lines().size() - 1) + 12.0


func _credit_lines() -> PackedStringArray:
	return ("Map: %s" % map.credit).split("; ")


## What a site is, in a few lines: in a world, with who holds it.
func describe(site: Dictionary) -> PackedStringArray:
	var tier: String = site.tier
	var what := "protected site" if tier == "protected" else "%s objective" % tier
	var lines := PackedStringArray([site.name, "%s, %s" % [site.kind, what], site.grid])
	if world != null and int(site.get("objective", -1)) >= 0:
		var hold: Dictionary = world.holds[int(site.objective)] if int(site.objective) < world.holds.size() else {}
		var holder := str(hold.get("holder", ""))
		if holder != "":
			var held := "Held by %s" % MapStyle.side_name(holder)
			if hold.get("contested", false):
				held += ", contested"
			lines.append(held)
	return lines
