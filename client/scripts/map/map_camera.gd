# SPDX-License-Identifier: AGPL-3.0-or-later
## The view of the map: drag to pan, and zoom with the mouse wheel, from
## the whole map down to half a metre a pixel, around the point under the
## pointer. Zooming glides rather than jumps. The view stays on the map,
## with a little room round its edges.
##
## The camera reports clicks on the map with [signal clicked]. The left
## and middle buttons drag the map too, so theirs is a press and release
## that hardly moves. The right button only clicks, and does so as it
## goes down, so that a hand still moving the mouse cannot turn the click
## into a drag.
class_name MapCamera
extends Camera2D

## The view moved or zoomed.
signal view_changed
## A click on the map, at a point on the plane, with the mouse button,
## and whether shift was held.
signal clicked(point: Vector2, button: MouseButton, shift: bool)

## The closest zoom, in screen pixels to a metre.
const MOST_PX_PER_M := 2.0
## How much one step of the wheel zooms.
const WHEEL_STEP := 1.2
## How quickly a zoom glides to where it is going: the share of the way
## left that it covers in a second, as a rate.
const GLIDE := 14.0
## How far the pointer may move, in screen pixels, for a press and
## release to count as a click.
const CLICK_SLOP_PX := 8.0
## How far past the map's edges the view may go, in screen pixels: room
## for the grid's labels, and to see that the map ends there.
const EDGE_ROOM_PX := 48.0
## How far inside the view, and clear of a panel over it, a point must be
## to count as showing, in screen pixels.
const CLEAR_PX := 40.0
## How fast the arrow keys pan, in screen pixels a second.
const KEY_PAN_PX := 700.0

## The map's size, in metres.
var map_size := Vector2.ONE
## The part of the screen the map shows in, clear of panels over it, in
## screen pixels; empty for the whole screen. Showing the whole map, and
## centring on a point, fit to it.
var view_rect := Rect2():
	set(value):
		view_rect = value
		_on_resized()

## The height of the strip at the foot of the view, in screen pixels, that
## has the scale bar and the map's credit written over the map. What is to
## show clear of the panels shows above it, and so does the whole map.
var foot_px := 0.0:
	set(value):
		foot_px = value
		_on_resized()

## The parts of the screen that panels over the map cover, such as the
## orders panel's. The view may go further past the map's edges while
## there are any, so that whatever lies under them can be moved out from
## there.
var covered: Array[Rect2] = []:
	set(value):
		if value == covered:
			return
		covered = value
		if is_inside_tree() and not _gliding:
			_moved()

## The zoom the view glides to, and the point on the plane it glides
## around: where that point is on the screen now, and where it goes. While
## zooming, the point under the pointer stays put.
var _target_zoom := 1.0
var _anchor_world := Vector2.ZERO
var _anchor_at := Vector2.ZERO
var _anchor_to := Vector2.ZERO
var _gliding := false
## The part of the view that no panel covers, and the view and panels it
## was worked out for.
var _clear := Rect2()
var _clear_for := []
## The mouse button held down, where it went down, and whether it has
## moved far enough to be a drag.
var _held := MOUSE_BUTTON_NONE
var _pressed_at := Vector2.ZERO
var _dragging := false


func _ready() -> void:
	get_viewport().size_changed.connect(_on_resized)


## Shows the whole map of this size, in metres.
func frame_map(size_m: Vector2) -> void:
	map_size = size_m
	show_all()


## Zooms out to show the whole map, clear of the panels over it if it fits
## beside them.
func show_all() -> void:
	_gliding = false
	var z := least_zoom()
	zoom = Vector2(z, z)
	_target_zoom = z
	var part := clear_rect()
	if part.size.x < map_size.x * z or part.size.y < map_size.y * z:
		part = _above_foot()
	position = map_size / 2.0 + _offset(part)
	_moved()


## The zoom at which the whole map fits in the view, with a margin.
func least_zoom() -> float:
	var view := _above_foot().size
	if map_size.x <= 0.0 or map_size.y <= 0.0 or view.x <= 0.0 or view.y <= 0.0:
		return 1.0
	return minf(view.x / map_size.x, view.y / map_size.y) * 0.95


## The part of the screen the map shows in: [member view_rect], or the
## whole screen.
func visible_rect() -> Rect2:
	var screen := get_viewport_rect()
	return view_rect.intersection(screen) if view_rect.has_area() else screen


## The part of the view above its foot.
func _above_foot() -> Rect2:
	var view := visible_rect()
	view.size.y = maxf(view.size.y - foot_px, 0.0)
	return view


## The biggest part of the view, above its foot, that no panel covers.
func clear_rect() -> Rect2:
	var view := _above_foot()
	if _clear_for != [view, covered]:
		_clear_for = [view, covered.duplicate()]
		_clear = Rect2()
		for part in _clear_parts():
			if part.get_area() > _clear.get_area():
				_clear = part
	return _clear


## Parts of the view, above its foot, that no panel covers: each as big as
## the edges of the view and the panels allow, among smaller ones.
func _clear_parts() -> Array[Rect2]:
	var view := _above_foot()
	var over: Array[Rect2] = []
	var xs: Array[float] = [view.position.x, view.end.x]
	var ys: Array[float] = [view.position.y, view.end.y]
	for panel in covered:
		var part := panel.intersection(view)
		if part.has_area():
			over.append(part)
			xs.append_array([part.position.x, part.end.x])
			ys.append_array([part.position.y, part.end.y])
	var parts: Array[Rect2] = []
	for left in xs:
		for right in xs:
			for top in ys:
				for bottom in ys:
					if left >= right or top >= bottom:
						continue
					var part := Rect2(left, top, right - left, bottom - top)
					if not over.any(part.intersects):
						parts.append(part)
	return parts


## How far the camera's point, at the middle of the screen, lies from the
## point at the middle of a part of the screen, on the plane.
func _offset(part: Rect2) -> Vector2:
	return (get_viewport_rect().size / 2.0 - part.get_center()) / zoom.x


## Screen pixels to a metre now.
func px_per_m() -> float:
	return zoom.x


## The point on the plane under a point on the screen.
func screen_to_world(screen: Vector2) -> Vector2:
	return get_viewport().get_canvas_transform().affine_inverse() * screen


## The point on the screen over a point on the plane.
func world_to_screen(world: Vector2) -> Vector2:
	return get_viewport().get_canvas_transform() * world


## Zooms by a factor around a point on the screen, gliding there.
func zoom_at(screen: Vector2, factor: float) -> void:
	_target_zoom = clampf(_target_zoom * factor, least_zoom(), MOST_PX_PER_M)
	_anchor_world = screen_to_world(screen)
	_anchor_at = screen
	_anchor_to = screen
	_gliding = true


## Centres a point on the plane in the part of the view that no panel
## covers, as far as the map's edges allow, zooming in to at least
## `least_px_per_m` screen pixels to a metre.
func centre_on(world: Vector2, least_px_per_m := 0.0) -> void:
	_gliding = false
	var z := clampf(maxf(zoom.x, least_px_per_m), least_zoom(), MOST_PX_PER_M)
	zoom = Vector2(z, z)
	_target_zoom = z
	position = _kept_on_map(world + _offset(clear_rect()), clear_rect())
	_moved()


## Shows all of a part of the plane, in the part of the view that no panel
## covers, no closer than `most_px_per_m` screen pixels to a metre.
func frame_part(part: Rect2, most_px_per_m: float) -> void:
	var room := clear_rect().grow(-2.0 * CLEAR_PX).size.max(Vector2(CLEAR_PX, CLEAR_PX))
	var z := most_px_per_m
	for axis in 2:
		if part.size[axis] > 0.0:
			z = minf(z, room[axis] / part.size[axis])
	z = clampf(z, least_zoom(), MOST_PX_PER_M)
	zoom = Vector2(z, z)
	centre_on(part.get_center())


## Whether a point on the plane shows, clear of any panel, with room for
## a unit's symbol round it.
func shows(world: Vector2) -> bool:
	var at := world_to_screen(world)
	if not _above_foot().grow(-CLEAR_PX).has_point(at):
		return false
	return not covered.any(func(panel: Rect2) -> bool: return panel.grow(CLEAR_PX).has_point(at))


## Glides just far enough to show a point on the plane, clear of any
## panel. It stays where it is when the point shows already.
func bring_clear(world: Vector2) -> void:
	if shows(world):
		return
	_target_zoom = zoom.x
	_anchor_world = world
	_anchor_at = world_to_screen(world)
	_anchor_to = clear_rect().get_center()
	for part in _clear_parts():
		var room := part.grow(-CLEAR_PX - 1.0)
		if room.size.x <= 0.0 or room.size.y <= 0.0:
			continue
		var to := _anchor_at.clamp(room.position, room.end)
		if to.distance_to(_anchor_at) < _anchor_to.distance_to(_anchor_at):
			_anchor_to = to
	_gliding = true


func _process(delta: float) -> void:
	# The arrow keys pan, unless they are moving about in a panel.
	if get_viewport().gui_get_focus_owner() == null:
		var pan := Input.get_vector("ui_left", "ui_right", "ui_up", "ui_down")
		if pan != Vector2.ZERO:
			position += pan * KEY_PAN_PX * delta / zoom.x
			_moved()
	if not _gliding:
		return
	var now := zoom.x
	var step := 1.0 - exp(-GLIDE * delta)
	var next := exp(lerpf(log(now), log(_target_zoom), step))
	if absf(next - _target_zoom) < _target_zoom * 0.002:
		next = _target_zoom
		_gliding = false
	zoom = Vector2(next, next)
	_anchor_at = _anchor_at.lerp(_anchor_to, step)
	if _anchor_at.distance_to(_anchor_to) < 0.5:
		_anchor_at = _anchor_to
	else:
		_gliding = true
	position = _anchor_world - (_anchor_at - get_viewport_rect().size / 2.0) / next
	_moved()


func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var button := event as InputEventMouseButton
		match button.button_index:
			MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN:
				if button.pressed and not _over_panel():
					# A wheel gives no factor; a touchpad gives part of a step.
					var steps := button.factor if button.factor > 0.0 else 1.0
					if button.button_index == MOUSE_BUTTON_WHEEL_DOWN:
						steps = -steps
					zoom_at(button.position, pow(WHEEL_STEP, steps))
					get_viewport().set_input_as_handled()
			MOUSE_BUTTON_LEFT, MOUSE_BUTTON_MIDDLE:
				_press(button)
			MOUSE_BUTTON_RIGHT:
				if button.pressed:
					clicked.emit(screen_to_world(button.position), button.button_index, button.shift_pressed)
					get_viewport().set_input_as_handled()
	elif event is InputEventMouseMotion and _held != MOUSE_BUTTON_NONE:
		var motion := event as InputEventMouseMotion
		if not _dragging and motion.position.distance_to(_pressed_at) > CLICK_SLOP_PX:
			_dragging = true
		if _dragging:
			_gliding = false
			position -= motion.relative / zoom.x
			_moved()
			get_viewport().set_input_as_handled()
	elif event is InputEventGesture and _over_panel():
		return
	elif event is InputEventMagnifyGesture:
		var magnify := event as InputEventMagnifyGesture
		zoom_at(magnify.position, magnify.factor)
		get_viewport().set_input_as_handled()
	elif event is InputEventPanGesture:
		var gesture := event as InputEventPanGesture
		_gliding = false
		position += gesture.delta * 20.0 / zoom.x
		_moved()
		get_viewport().set_input_as_handled()
	elif event.is_action_pressed("ui_home"):
		show_all()
		get_viewport().set_input_as_handled()
	elif event is InputEventKey and event.is_pressed():
		var key := event as InputEventKey
		var centre := get_viewport_rect().size / 2.0
		match key.keycode:
			KEY_EQUAL, KEY_PLUS, KEY_KP_ADD:
				zoom_at(centre, WHEEL_STEP * WHEEL_STEP)
				get_viewport().set_input_as_handled()
			KEY_MINUS, KEY_KP_SUBTRACT:
				zoom_at(centre, 1.0 / (WHEEL_STEP * WHEEL_STEP))
				get_viewport().set_input_as_handled()


## Whether the pointer is over a panel. Godot passes on the wheel's turns
## that a panel makes no use of, such as at the end of a list, and those
## must not zoom the map.
func _over_panel() -> bool:
	return get_viewport().gui_get_hovered_control() != null


func _press(button: InputEventMouseButton) -> void:
	if button.pressed:
		if _held == MOUSE_BUTTON_NONE:
			_held = button.button_index
			_pressed_at = button.position
			_dragging = false
		return
	if button.button_index != _held:
		return
	if not _dragging:
		clicked.emit(screen_to_world(button.position), button.button_index, button.shift_pressed)
	_held = MOUSE_BUTTON_NONE
	_dragging = false
	get_viewport().set_input_as_handled()


## After the view moved or zoomed: keeps the view on the map, however far
## it is dragged, moves the view at once, and says so.
func _moved() -> void:
	# Either the whole view or the part clear of its foot and the panels
	# keeps to the map's edges, whichever asks for less.
	var whole := _kept_on_map(position, visible_rect())
	var clear := _kept_on_map(position, clear_rect())
	for axis in 2:
		position[axis] = whole[axis] if absf(whole[axis] - position[axis]) < absf(clear[axis] - position[axis]) else clear[axis]
	force_update_scroll()
	view_changed.emit()


## The camera's place nearest to `wanted` that keeps a part of the view on
## the map: its edges at most [constant EDGE_ROOM_PX] past the map's.
## Where the whole map fits in that part, the map stays in it instead.
func _kept_on_map(wanted: Vector2, part: Rect2) -> Vector2:
	var shift := _offset(part)
	var half := part.size / 2.0 / zoom.x
	var room := Vector2(EDGE_ROOM_PX, EDGE_ROOM_PX) / zoom.x
	var least := half - room
	var most := map_size - half + room
	for axis in 2:
		if least[axis] > most[axis]:
			# Smaller than the view: anywhere that keeps it all in sight.
			var held := least[axis]
			least[axis] = most[axis]
			most[axis] = held
	return (wanted - shift).clamp(least, most) + shift


func _on_resized() -> void:
	if not is_inside_tree():
		return
	if zoom.x < least_zoom():
		show_all()
	else:
		_moved()
