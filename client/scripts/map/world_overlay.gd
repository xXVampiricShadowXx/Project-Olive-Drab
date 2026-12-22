# SPDX-License-Identifier: AGPL-3.0-or-later
## What the seat's side knows of the world, over the map: its own units
## where they are now, the rest of each moving unit's route, and its
## reports of the enemy, each in the square the report puts it in and with
## its age beside it. Lines join the units in a contact to the enemy they
## fight, and a ring shows how far the picked unit's weapons reach.
## Pointing at anything says what it is; in a world, this overlay draws
## every tip, the map's sites' too. The order being written for the
## picked unit shows as a yellow line: the way the server says the unit
## would take, or, until it has said so, straight through the places the
## order names. An orange one shows where the unit would fall back to.
##
## Units move between the server's updates, so it draws afresh each frame.
class_name WorldOverlay
extends Control

## How near the pointer must be to an enemy report to point at it.
const HOVER_PX := 14.0
## How strongly a report is drawn, by how sure it is now.
const SURENESS := {"confirmed": 1.0, "reported": 0.85, "suspected": 0.6, "none": 0.3}
## The least size of a report's square on the screen for it to be drawn.
const SQUARE_FROM_PX := 8.0
## The size of a unit's id beside it, and of smaller print.
const LABEL_SIZE := 15
const SMALL_SIZE := 13
## Room between a unit's symbol and its id.
const LABEL_GAP := 4.0
## How close in the map must be, in screen pixels to a metre, for a
## report's age to show beside it. In a contact it always does.
const AGES_FROM := 0.14
## The least size of the ring of a unit's reach for it to be drawn.
const REACH_FROM_PX := 24.0
## The least length of the way a unit would fall back for its end to have
## a label.
const FALL_BACK_FROM_PX := 40.0

var map: MapData
var camera: MapCamera
var map_overlay: MapOverlay
var state: WorldState
## The id of the unit the player picked, or empty.
var selected := ""
## What is under the pointer: a `unit` by its id or an `enemy` report by
## its label, or empty. A unit counts too while its row in the side
## panel's list is.
var hovered := {}
## The panel where the player writes orders, whose order this draws.
var orders: OrdersPanel
## The panel that lists the side's units.
var side_panel: SidePanel
## Draws the tip by the pointer, over the panels.
var _tip: Control


func _ready() -> void:
	mouse_filter = MOUSE_FILTER_IGNORE
	set_anchors_preset(PRESET_FULL_RECT)
	_tip = Control.new()
	_tip.mouse_filter = MOUSE_FILTER_IGNORE
	_tip.z_index = 1
	_tip.draw.connect(_draw_tip)
	add_child(_tip)


func setup(map_data: MapData, map_camera: MapCamera, overlay: MapOverlay) -> void:
	map = map_data
	camera = map_camera
	map_overlay = overlay


## Shows a world, or nothing with null.
func show_world(world_state: WorldState) -> void:
	state = world_state
	selected = ""
	hovered = {}
	queue_redraw()
	_tip.queue_redraw()


## The id of the unit drawn under a point of the screen, or empty.
func unit_at(screen: Vector2) -> String:
	var found := _thing_at(screen, _now())
	return str(found.get("unit", ""))


## Where the units' labels are on the screen, by the units' ids, for
## checks.
func label_places() -> Dictionary:
	return _labels_of(_units_shown(_now()), get_theme_default_font(), camera.visible_rect())


## The part of the plane a contact takes up: its units, and the enemy in
## it where the side's reports put them.
func contact_rect(number: int) -> Rect2:
	var points := _points_in(state.contact(number), _now())
	var all: Array = points.own + points.enemy
	if all.is_empty():
		return Rect2(map.width_m / 2.0, map.height_m / 2.0, 0.0, 0.0)
	var part := Rect2(all[0], Vector2.ZERO)
	for point: Vector2 in all:
		part = part.expand(point)
	return part


## A unit's place on the plane at the time `t`.
func point_of(own: Dictionary, t: float) -> Vector2:
	var at := state.place_of(own, t)
	return map.to_world(at.x, at.y)


func _now() -> float:
	return state.now(Time.get_ticks_msec())


func _showing() -> bool:
	return state != null and state.has_world() and map != null


func _process(_delta: float) -> void:
	if not _showing():
		return
	hovered = _thing_at(map_overlay.pointer, _now())
	if side_panel != null and side_panel.pointed != "":
		hovered = {"unit": side_panel.pointed}
	queue_redraw()
	_tip.queue_redraw()


func _draw() -> void:
	if not _showing():
		return
	var t := _now()
	var font := get_theme_default_font()
	var area := camera.visible_rect()
	_draw_report_squares()
	_draw_reach(t, font)
	_draw_routes(t)
	_draw_draft(t, font)
	_draw_contacts(t, font)
	_draw_enemies(t, font, area)
	_draw_units(t, font, area)


## Says what is under the pointer, beside it.
func _draw_tip() -> void:
	if not _showing():
		return
	var lines := PackedStringArray()
	if hovered.has("unit"):
		lines = Describe.unit(state, map.frame, state.unit(hovered.unit), _now())
	elif hovered.has("enemy"):
		lines = Describe.enemy(state.enemy(hovered.enemy), _now())
		var fight := _contact_with(str(hovered.enemy))
		if not fight.is_empty():
			lines.append("In contact %d" % int(fight.id))
	elif not map_overlay.hovered.is_empty():
		lines = map_overlay.describe(map_overlay.hovered)
	Tip.draw(_tip, get_theme_default_font(), map_overlay.pointer, camera.visible_rect(), lines)


func _screen_of(x: float, y: float) -> Vector2:
	return camera.world_to_screen(map.to_world(x, y))


func _sureness(report: Dictionary) -> float:
	return SURENESS.get(str(report.get("now", "none")), SURENESS.none)


## Each report's square, where it is big enough on the screen to see:
## 10 m confirmed, 100 m reported, 1 km suspected.
func _draw_report_squares() -> void:
	for report: Dictionary in state.enemies:
		var half := float(report.get("square_m", 0)) / 2.0
		var x := float(report.get("x", 0))
		var y := float(report.get("y", 0))
		var corner := _screen_of(x - half, y + half)
		var square := Rect2(corner, _screen_of(x + half, y - half) - corner)
		if square.size.x < SQUARE_FROM_PX:
			continue
		var sure := _sureness(report)
		draw_rect(square, Color(MapStyle.HOSTILE_FILL, 0.16 * sure))
		draw_rect(square, Color(MapStyle.HOSTILE_FILL.darkened(0.3), 0.7 * sure), false, 1.0)


## How far the picked unit's weapons reach from where it is now.
func _draw_reach(t: float, font: Font) -> void:
	var own := state.unit(selected)
	if str(own.get("status", "")) != "on_map":
		return
	var reach := float(state.kind_of(own).get("weapon_m", 0))
	var radius := reach * camera.px_per_m()
	if radius < REACH_FROM_PX:
		return
	var at := camera.world_to_screen(point_of(own, t))
	draw_circle(at, radius, Color(MapStyle.REACH, 0.06), true)
	draw_circle(at, radius, Color(MapStyle.REACH, 0.8), false, 1.5, true)
	# What the ring is, at the first place round it that shows, from its top.
	var clear := camera.clear_rect().grow_individual(-90.0, -24.0, -90.0, -24.0)
	for turn: float in [0.0, 0.125, -0.125, 0.25, -0.25, 0.375, -0.375, 0.5]:
		var place := at + Vector2.UP.rotated(turn * TAU) * radius
		if clear.has_point(place):
			_draw_label(font, place + Vector2(0.0, -4.0 if absf(turn) < 0.3 else 16.0), "%s's weapons reach %s" % [selected, Describe.distance(reach)], SMALL_SIZE, MapStyle.REACH, true)
			break


## Where each moving unit is going: the rest of its route, from where it
## is now.
func _draw_routes(t: float) -> void:
	for own: Dictionary in state.units:
		var route: Dictionary = own.get("route", {})
		var points: Array = route.get("points", [])
		if points.is_empty() or str(own.get("status", "")) != "on_map":
			continue
		var line := PackedVector2Array([camera.world_to_screen(point_of(own, t))])
		for point: Array in points:
			if float(point[0]) > t:
				line.append(_screen_of(point[1], point[2]))
		if line.size() < 2:
			continue
		var width := 2.5 if str(own.get("id", "")) == selected else 1.5
		for i in line.size() - 1:
			draw_dashed_line(line[i], line[i + 1], MapStyle.ROUTE, width, 6.0, true, true)
		var end := line[line.size() - 1]
		draw_circle(end, 4.0, Color.WHITE, true, -1.0, true)
		draw_circle(end, 4.0, MapStyle.ROUTE, false, 1.5, true)


## The way the order being written takes its unit, on the screen: as the
## server says or, until it has said so, straight through the places the
## order names. Empty when there is no such order.
func way_of_draft() -> PackedVector2Array:
	if orders == null or not orders.visible or orders.draft == null:
		return PackedVector2Array()
	var way := _way_on_screen((orders.preview.get("route", {}) as Dictionary).get("points", []))
	if way.is_empty():
		var places := _places_of_draft()
		if not places.is_empty():
			way.append(camera.world_to_screen(point_of(state.unit(orders.draft.unit), _now())))
			way.append_array(places)
	return way


## Each place the order being written has its unit pass, and where it
## goes, on the screen.
func _places_of_draft() -> PackedVector2Array:
	var places := PackedVector2Array()
	var draft := orders.draft
	if draft.moves():
		for stop: Vector2 in draft.via:
			places.append(_screen_of(stop.x, stop.y))
		if draft.action == "move" and draft.has_to:
			places.append(_screen_of(draft.to.x, draft.to.y))
	return places


## The order being written: the way it takes the unit, the places it
## names, when the unit gets there, and where it would fall back to.
func _draw_draft(t: float, font: Font) -> void:
	if orders == null or not orders.visible or orders.draft == null:
		return
	var draft := orders.draft
	if str(state.unit(draft.unit).get("status", "")) != "on_map":
		return
	var back := _way_on_screen((orders.preview.get("fall_back", {}) as Dictionary).get("points", []))
	_draw_way(back, MapStyle.IN_CONTACT)
	var way := way_of_draft()
	_draw_way(way, MapStyle.SELECTED)
	var places := _places_of_draft()
	for i in places.size():
		var last := i == places.size() - 1 and draft.action == "move"
		draw_circle(places[i], 6.0 if last else 4.0, MapStyle.SELECTED, true, -1.0, true)
		draw_circle(places[i], 6.0 if last else 4.0, MapStyle.SYMBOL_FRAME, false, 1.5, true)
	_draw_withdrawal(draft, back, font)
	var arrival := PreviewWords.arrival(draft, orders.preview, t)
	if arrival != "":
		_draw_label(font, way[way.size() - 1] + Vector2(0.0, -12.0), "%s %s" % [draft.unit, arrival], LABEL_SIZE, MapStyle.SYMBOL_FRAME, true)


## The place the order names to withdraw to, and the end of the way
## `back` that the unit would take now if it had to, where that is
## elsewhere.
func _draw_withdrawal(draft: OrderDraft, back: PackedVector2Array, font: Font) -> void:
	var ink := MapStyle.IN_CONTACT.darkened(0.3)
	if draft.response != "" and draft.has_withdraw_to:
		var at := _screen_of(draft.withdraw_to.x, draft.withdraw_to.y)
		draw_circle(at, 7.0, MapStyle.IN_CONTACT, false, 2.5, true)
		draw_line(at - Vector2(4, 4), at + Vector2(4, 4), MapStyle.IN_CONTACT, 2.0, true)
		draw_line(at - Vector2(4, -4), at + Vector2(4, -4), MapStyle.IN_CONTACT, 2.0, true)
		_draw_label(font, at + Vector2(10.0, 5.0), "%s withdraws here" % draft.unit, LABEL_SIZE, ink)
		if not back.is_empty() and back[back.size() - 1].distance_to(at) < 10.0:
			return
	if back.is_empty():
		return
	var end := back[back.size() - 1]
	draw_circle(end, 5.0, MapStyle.IN_CONTACT, true, -1.0, true)
	draw_circle(end, 5.0, Color.WHITE, false, 1.5, true)
	if back[0].distance_to(end) >= FALL_BACK_FROM_PX:
		_draw_label(font, end + Vector2(9.0, 5.0), "%s falls back here if it must" % draft.unit, SMALL_SIZE, ink)


## A way's points, `[time, x, y]`, on the screen.
func _way_on_screen(points: Array) -> PackedVector2Array:
	var line := PackedVector2Array()
	for point: Array in points:
		line.append(_screen_of(point[1], point[2]))
	return line


## Draws a way a unit would take as a dashed line, over a dark one, since
## roads are much the same colour.
func _draw_way(line: PackedVector2Array, colour: Color) -> void:
	if line.size() < 2:
		return
	draw_polyline(line, Color(MapStyle.SYMBOL_FRAME, 0.6), 5.0, true)
	for i in line.size() - 1:
		draw_dashed_line(line[i], line[i + 1], colour, 2.5, 8.0, true, true)


## Each contact: lines from its units to the enemy nearest them in it, and
## from the enemy in it to the nearest unit, with its number over them.
func _draw_contacts(t: float, font: Font) -> void:
	for contact: Dictionary in state.contacts:
		var points := _points_in(contact, t)
		var drawn := []
		for sides: Array in [[points.own, points.enemy], [points.enemy, points.own]]:
			for from: Vector2 in sides[0]:
				var to := _nearest(from, sides[1])
				if to == Vector2.INF or drawn.has([from, to]) or drawn.has([to, from]):
					continue
				drawn.append([from, to])
				var line := [camera.world_to_screen(from), camera.world_to_screen(to)]
				# Over a light one, since main roads are much the same colour.
				draw_line(line[0], line[1], Color(1, 1, 1, 0.85), 5.0, true)
				draw_dashed_line(line[0], line[1], MapStyle.FIGHTING, 2.5, 6.0, true, true)
		var top := Vector2(0.0, INF)
		var middle := 0.0
		var all: Array = points.own + points.enemy
		for point: Vector2 in all:
			var at := camera.world_to_screen(point)
			middle += at.x / all.size()
			top.y = minf(top.y, at.y)
		if not all.is_empty():
			_draw_label(font, Vector2(middle, top.y - 22.0), "Contact %d" % int(contact.get("id", 0)), LABEL_SIZE, MapStyle.FIGHTING, true)


## Where a contact's units are on the plane, and the enemy in it by the
## reports still worth going by.
func _points_in(contact: Dictionary, t: float) -> Dictionary:
	var points := {"own": [], "enemy": []}
	for own in state.units_in(int(contact.get("id", 0))):
		points.own.append(point_of(own, t))
	for label: Variant in contact.get("enemies", []):
		var report := state.enemy(str(label))
		if str(report.get("now", "none")) != "none":
			points.enemy.append(map.to_world(float(report.get("x", 0)), float(report.get("y", 0))))
	return points


## The point nearest `from`, or [constant Vector2.INF] when there is none.
static func _nearest(from: Vector2, points: Array) -> Vector2:
	var best := Vector2.INF
	for point: Vector2 in points:
		if best == Vector2.INF or from.distance_to(point) < from.distance_to(best):
			best = point
	return best


## The contact the side takes an enemy unit to be in, by its label, or an
## empty dictionary.
func _contact_with(label: String) -> Dictionary:
	for contact: Dictionary in state.contacts:
		if (contact.get("enemies", []) as Array).has(label):
			return contact
	return {}


func _draw_enemies(t: float, font: Font, area: Rect2) -> void:
	for report: Dictionary in state.enemies:
		var at := _screen_of(float(report.get("x", 0)), float(report.get("y", 0)))
		if not area.grow(UnitSymbol.DIAMOND).has_point(at):
			continue
		var label := str(report.get("label", ""))
		UnitSymbol.draw_hostile(self, at, label.get_slice(" ", 1), font, _sureness(report))
		if not report.get("in_view", false) and (camera.px_per_m() >= AGES_FROM or not _contact_with(label).is_empty()):
			var age := WorldState.span_text(t - float(report.get("reported", 0)))
			_draw_label(font, at + Vector2(UnitSymbol.DIAMOND + 3.0, 5.0), age, SMALL_SIZE, Color(MapStyle.REPORT_AGE, maxf(0.55, _sureness(report))))
		if hovered.get("enemy", "") == label:
			draw_circle(at, UnitSymbol.DIAMOND + 4.0, MapStyle.SELECTED, false, 2.0, true)


func _draw_units(t: float, font: Font, area: Rect2) -> void:
	var pulse := 0.5 + 0.5 * sin(Time.get_ticks_msec() / 160.0)
	var shown := _units_shown(t)
	for each in shown:
		var own: Dictionary = each.own
		var box: Rect2 = each.box
		if own.has("contact"):
			draw_rect(box.grow(4.0), Color(MapStyle.IN_CONTACT, 0.4 + 0.6 * pulse), false, 3.0)
		if each.id == selected or hovered.get("unit", "") == each.id:
			draw_rect(box.grow(2.5), MapStyle.SELECTED, false, 2.5)
		UnitSymbol.draw_friend(self, box.get_center(), str(own.get("kind", "")), each.alpha)
		var strength := str(own.get("strength", "fresh"))
		if not each.coming and strength != "fresh":
			var mark := Rect2(box.end - Vector2(7, 7), Vector2(6, 6))
			draw_rect(mark, MapStyle.STRENGTH.get(strength, Color.WHITE))
			draw_rect(mark, MapStyle.SYMBOL_FRAME, false, 1.0)
	var labels := _labels_of(shown, font, area)
	for each in shown:
		if labels.has(each.id):
			var room: Rect2 = labels[each.id]
			_draw_label(font, Vector2(room.position.x, room.end.y - 2.5), each.label, LABEL_SIZE, Color(0.05, 0.1, 0.25, each.alpha))


## The units in the view, as they are drawn, each over those before it:
## the ones still to come, faded, where they will come onto the map, the
## last of them first; then the ones on the map, and over them all the
## picked one. Each has its `id`, the unit itself as `own`, whether it is
## still `coming`, the `box` its symbol fills on the screen, its `label`,
## and how strongly it is drawn, `alpha`.
func _units_shown(t: float) -> Array[Dictionary]:
	var shown: Array[Dictionary] = []
	var area := camera.visible_rect()
	for own: Dictionary in state.units:
		var status := str(own.get("status", ""))
		var box := UnitSymbol.friend_box(camera.world_to_screen(point_of(own, t)))
		if status == "left" or not area.intersects(box):
			continue
		var id := str(own.get("id", ""))
		var coming := status == "coming"
		var arrives := float(own.get("arrives", 0))
		shown.append({
			"id": id,
			"own": own,
			"coming": coming,
			"box": box,
			"label": "%s %s" % [id, WorldState.time_text(arrives).get_slice(" ", 1)] if coming and arrives > 0.0 else id,
			"alpha": 0.45 if coming else 1.0,
			"over": [2 if id == selected else (0 if coming else 1), -arrives if coming else 0.0, shown.size()],
		})
	shown.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.over < b.over)
	return shown


## Where the labels of the units shown go, by the units' ids: each to the
## right of its unit's symbol, or on another side where something is there
## already. One with no room at all is left out, and so is that of a unit
## still to come whose symbol is under another: pointing at a unit says
## which it is.
func _labels_of(shown: Array[Dictionary], font: Font, area: Rect2) -> Dictionary:
	var labels := {}
	var taken: Array[Rect2] = []
	for each in shown:
		taken.append(each.box)
	for i in range(shown.size() - 1, -1, -1):
		var box: Rect2 = shown[i].box
		if shown[i].coming and taken.slice(i + 1).any(box.intersects):
			continue
		var width := font.get_string_size(shown[i].label, HORIZONTAL_ALIGNMENT_LEFT, -1, LABEL_SIZE).x
		var least := box.position - Vector2(width + LABEL_GAP, LABEL_SIZE + LABEL_GAP)
		var most := box.end + Vector2(LABEL_GAP, LABEL_GAP)
		var middle := box.get_center() - Vector2(width, LABEL_SIZE) / 2.0
		for at: Vector2 in [Vector2(most.x, middle.y), Vector2(least.x, middle.y), Vector2(middle.x, least.y), Vector2(middle.x, most.y)]:
			var room := Rect2(at, Vector2(width, LABEL_SIZE))
			if area.encloses(room) and not taken.any(room.intersects):
				labels[shown[i].id] = room
				taken.append(room)
				break
	return labels


## Writes over the map, in a white halo as strong as the colour: from the
## point given, or with its middle there.
func _draw_label(font: Font, at: Vector2, text: String, font_size: int, colour: Color, centred := false) -> void:
	var origin := at
	if centred:
		origin.x -= font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size).x / 2.0
	draw_string_outline(font, origin, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, 4, Color(1, 1, 1, 0.85 * colour.a))
	draw_string(font, origin, text, HORIZONTAL_ALIGNMENT_LEFT, -1, font_size, colour)


## What is drawn under a point of the screen: a unit first, the one on
## top, then the nearest enemy report.
func _thing_at(screen: Vector2, t: float) -> Dictionary:
	if not _showing() or not camera.visible_rect().has_point(screen):
		return {}
	var shown := _units_shown(t)
	for i in range(shown.size() - 1, -1, -1):
		var box: Rect2 = shown[i].box
		if box.grow(2.0).has_point(screen):
			return {"unit": shown[i].id}
	var best := {}
	var nearest := HOVER_PX
	for report: Dictionary in state.enemies:
		var d := _screen_of(float(report.get("x", 0)), float(report.get("y", 0))).distance_to(screen)
		if d <= nearest:
			nearest = d
			best = {"enemy": str(report.get("label", ""))}
	return best
