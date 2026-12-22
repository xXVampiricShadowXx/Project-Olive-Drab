# SPDX-License-Identifier: AGPL-3.0-or-later
## What the seat's side knows of its world: the snapshot the server sent
## when the seat was taken, with each update since taken in, as the
## protocol (docs/reference/protocol.md) describes. It holds the
## messages' own dictionaries, as the server wrote them.
##
## Between updates the world's clock runs on at the world's speed, and a
## moving unit goes along its route, so [method now] and [method place_of]
## answer for any moment.
class_name WorldState
extends RefCounted

## The world: `name`, `map`, `start`, `end`, `speed` and `frame`.
var world := {}
## The seat's own side: `side`, `name` and `ways`.
var side := {}
## The seat: `name`, `side`, and the `units` it commands, empty for all
## of its side's.
var seat := {}
## What the server takes beyond what the protocol's first version began
## with: `after_contact` in an order, orders to `instruct`, and the message
## `preview`. An older server takes none of them, and would end the
## connection over one.
var takes: Array = []
## The map's objectives and protected sites, each with `name`, `kind`,
## `tier` and `at`.
var objectives: Array = []
var protected: Array = []
## The latest clock: `now`, `time`, `ended`, `begun`, and `begins_in_s`
## where the world begins by itself later.
var clock := {}
var light := ""
var conditions: Array = []
## The side's own units, in the scenario's order, and its enemy reports.
var units: Array = []
var enemies: Array = []
## Who holds each objective, in the order of [member objectives], and
## which of the side's units stand on it.
var holds: Array = []
## The open contacts the side's units are in, by number.
var contacts: Array = []
## How the world went for the side, once it has ended, as the protocol's
## `summary` has it. It stays empty with an older server.
var summary := {}
## The types of the side's own units, by the name a unit's `kind` gives.
var kinds := {}
## The numbers in the world's rules that a player plans by.
var rules := {}
## The side's log, in order, and the number of its last entry.
var entries: Array = []
var last_seq := 0
## How many log entries never came: gaps in the numbers.
var lost_entries := 0

## When the clock last came, by [method Time.get_ticks_msec].
var _clock_at_ms := 0
## Whether the world's clock runs: not before the world begins, while it
## stays at the start, nor once it ends.
var _running := false
var _unit_at := {}
var _enemy_at := {}


## Whether a snapshot has come.
func has_world() -> bool:
	return not world.is_empty()


## The side, `nato` or `russia`.
func side_id() -> String:
	return str(side.get("side", seat.get("side", "")))


## Takes in the snapshot that follows `seated`. The log it brings is
## added to the one already held, for a seat taken again with
## `log_after`. Gives back the entries it added.
func take_snapshot(snapshot: Dictionary, received_ms: int) -> Array:
	world = snapshot.get("world", {})
	side = snapshot.get("side", {})
	objectives = snapshot.get("objectives", [])
	protected = snapshot.get("protected", [])
	var view: Dictionary = snapshot.get("view", {})
	clock = view.get("clock", {})
	_clock_at_ms = received_ms
	# An older server doesn't say whether the world has begun. While its
	# clock is still at its start it may not have: it runs once an update
	# shows it moving.
	_running = bool(clock.get("begun", float(clock.get("now", 0)) > float(world.get("start", 0))))
	light = str(view.get("light", ""))
	conditions = view.get("conditions", [])
	units = view.get("units", [])
	enemies = view.get("enemies", [])
	holds = view.get("holds", [])
	contacts = view.get("contacts", [])
	summary = view.get("summary", {})
	rules = snapshot.get("rules", {})
	kinds = {}
	for kind: Dictionary in snapshot.get("kinds", []):
		kinds[str(kind.get("id", ""))] = kind
	_index()
	return _add_entries(snapshot.get("log", []))


## Takes in an update. Gives back what changed: the ids of `units`, the
## labels of `enemies`, the places in the list of `holds`, the new log
## `entries`, whether the `contacts`, the `light` or the `conditions`
## changed, and whether the world `ended` with it.
func take_update(update: Dictionary, received_ms: int) -> Dictionary:
	var changed := {
		"units": [], "enemies": [], "holds": [], "entries": [], "contacts": false, "light": false, "conditions": false, "ended": false,
	}
	var over := ended()
	_take_clock(update.get("clock", clock), received_ms)
	changed.ended = ended() and not over
	if update.has("light"):
		light = str(update.light)
		changed.light = true
	if update.has("conditions"):
		conditions = update.conditions
		changed.conditions = true
	for own: Dictionary in update.get("units", []):
		var id := str(own.get("id", ""))
		if _unit_at.has(id):
			units[_unit_at[id]] = own
		else:
			_unit_at[id] = units.size()
			units.append(own)
		changed.units.append(id)
	for report: Dictionary in update.get("enemies", []):
		var label := str(report.get("label", ""))
		if _enemy_at.has(label):
			enemies[_enemy_at[label]] = report
		else:
			_enemy_at[label] = enemies.size()
			enemies.append(report)
		changed.enemies.append(label)
	for change: Dictionary in update.get("holds", []):
		var at := int(change.get("objective", -1))
		if at >= 0 and at < holds.size():
			var hold := change.duplicate()
			hold.erase("objective")
			holds[at] = hold
			changed.holds.append(at)
	if update.has("contacts"):
		contacts = update.contacts
		changed.contacts = true
	summary = update.get("summary", summary)
	changed.entries = _add_entries(update.get("log", []))
	return changed


## The unit with this id, or an empty dictionary.
func unit(id: String) -> Dictionary:
	return units[_unit_at[id]] if _unit_at.has(id) else {}


## The ids of the side's units, in the scenario's order.
func unit_ids() -> Array:
	return units.map(func(own: Dictionary) -> String: return str(own.get("id", "")))


## The report of the enemy unit with this label, or an empty dictionary.
func enemy(label: String) -> Dictionary:
	return enemies[_enemy_at[label]] if _enemy_at.has(label) else {}


## The open contact with this number, or an empty dictionary.
func contact(number: int) -> Dictionary:
	for open: Dictionary in contacts:
		if int(open.get("id", 0)) == number:
			return open
	return {}


## The side's units in a contact, in the scenario's order.
func units_in(number: int) -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for own: Dictionary in units:
		if own.has("contact") and int(own.contact) == number:
			out.append(own)
	return out


## The seat's units in a contact that have no instruction for it: it
## waits on the player, until the world ends.
func awaiting(number: int) -> Array[String]:
	var out: Array[String] = []
	if ended():
		return out
	for own in units_in(number):
		var id := str(own.get("id", ""))
		if commands(id) and (own.get("on_contact", {}) as Dictionary).is_empty():
			out.append(id)
	return out


## What a unit's type can do, or an empty dictionary for a type the
## server did not describe.
func kind_of(own: Dictionary) -> Dictionary:
	return kinds.get(str(own.get("kind", "")), {})


## Whether the seat commands a unit: a seat with no units of its own
## commands all of its side's.
func commands(id: String) -> bool:
	var own: Array = seat.get("units", [])
	return own.is_empty() or own.has(id)


## Whether the world has begun: until then, its clock stands at its start.
func begun() -> bool:
	return bool(clock.get("begun", _running or ended()))


## Whether the world has ended: nothing happens in it any more, and it
## takes no more orders.
func ended() -> bool:
	return bool(clock.get("ended", false))


## How many real seconds are left until the world begins by itself, or -1
## when it doesn't: it has begun, or it waits for its host.
func begins_in(at_ms: int) -> float:
	if begun() or not clock.has("begins_in_s"):
		return -1.0
	return maxf(0.0, float(clock.begins_in_s) - (at_ms - _clock_at_ms) / 1000.0)


## The world's time now, in seconds since 00:00 on Day 1: the last
## clock, run on at the world's speed for the time since it came, up to
## the world's end. A world that has not begun, or has ended, stays at
## the last clock.
func now(at_ms: int) -> float:
	var then := float(clock.get("now", 0))
	if ended() or not _running:
		return then
	var speed := float(world.get("speed", 1))
	var later := then + maxf(0.0, (at_ms - _clock_at_ms) / 1000.0) * speed
	return minf(later, float(world.get("end", later)))


## Where a unit is at a moment, in metres east and north of the map's
## south-west corner: along its route while it moves, where it stands
## otherwise.
func place_of(own: Dictionary, t: float) -> Vector2:
	var route: Dictionary = own.get("route", {})
	var points: Array = route.get("points", [])
	if not points.is_empty():
		return along(points, t)
	var at: Dictionary = own.get("at", {})
	return Vector2(float(at.get("x", 0)), float(at.get("y", 0)))


## The place at a moment on a route given as `[time, x, y]` points:
## between the two points either side of it, in a straight line at an
## even pace; the first point before the route starts, the last after it
## ends.
static func along(points: Array, t: float) -> Vector2:
	var first: Array = points[0]
	if t <= float(first[0]):
		return Vector2(first[1], first[2])
	for i in range(1, points.size()):
		var b: Array = points[i]
		if t <= float(b[0]):
			var a: Array = points[i - 1]
			var span := float(b[0]) - float(a[0])
			var share := 1.0 if span <= 0.0 else (t - float(a[0])) / span
			return Vector2(a[1], a[2]).lerp(Vector2(b[1], b[2]), share)
	var last: Array = points[points.size() - 1]
	return Vector2(last[1], last[2])


## A world time as people read it: `D1 08:30`, or `D1 08:30:15` with
## seconds.
static func time_text(t: float, seconds := false) -> String:
	var whole := floori(t)
	@warning_ignore("integer_division")
	var day := whole / 86400 + 1
	var in_day := whole % 86400
	@warning_ignore("integer_division")
	var text := "D%d %02d:%02d" % [day, in_day / 3600, (in_day % 3600) / 60]
	if seconds:
		text += ":%02d" % (in_day % 60)
	return text


## A world time as a clock shows it beside the time `now`: `08:30:15` on
## the same day, and `D2 08:30:15` on another.
static func clock_text(t: float, now_t: float, seconds := true) -> String:
	var text := time_text(t, seconds)
	return text.get_slice(" ", 1) if floori(t / 86400.0) == floori(now_t / 86400.0) else text


## A time the server wrote, `D1 08:30` or `D1 08:30:15`, in seconds since
## 00:00 on Day 1, or -1 if it is not one.
static func read_time(text: String) -> float:
	var day := text.get_slice(" ", 0)
	var parts := text.get_slice(" ", 1).split(":")
	if not text.begins_with("D") or not day.substr(1).is_valid_int() or parts.size() < 2:
		return -1.0
	var t := (int(day.substr(1)) - 1) * 86400 + int(parts[0]) * 3600 + int(parts[1]) * 60
	return float(t + (int(parts[2]) if parts.size() > 2 else 0))


## How long a time is, as people say it: `42 s`, `6 min 20 s`, `27 min`
## or `1 h 05 min`. It gives seconds under ten minutes only.
static func span_text(seconds: float) -> String:
	var whole := maxi(0, roundi(seconds))
	if whole < 60:
		return "%d s" % whole
	@warning_ignore("integer_division")
	var minutes := whole / 60
	if whole < 600:
		return "%d min %02d s" % [minutes, whole % 60] if whole % 60 > 0 else "%d min" % minutes
	if whole < 3600:
		return "%d min" % minutes
	@warning_ignore("integer_division")
	return "%d h %02d min" % [minutes / 60, minutes % 60]


## How long until a world time, as people say it: `in 6 min 20 s`, or
## `now` once it has come. In a world that runs at another speed than
## real time, it says how long that is for the player too: `in 6 min
## 20 s (14 s for you)`.
func until_text(t: float, now_t: float) -> String:
	var left := t - now_t
	if left < 0.5:
		return "now"
	var text := "in %s" % span_text(left)
	var speed := float(world.get("speed", 1))
	if speed > 0.0 and speed != 1.0:
		text += " (%s for you)" % span_text(left / speed)
	return text


## The holder of an objective, from the seat's side: `own`, `enemy`, or
## empty when nobody holds it; whether it is contested; and the side's own
## `units` on it, as the protocol gives them.
func hold_of(index: int) -> Dictionary:
	if index < 0 or index >= holds.size():
		return {"holder": "", "contested": false, "units": []}
	var hold: Dictionary = holds[index]
	var holder := str(hold.get("holder", ""))
	var whose := ""
	if holder != "":
		whose = "own" if holder == side_id() else "enemy"
	return {"holder": whose, "contested": bool(hold.get("contested", false)), "units": hold.get("units", [])}


## The report that puts an enemy unit nearest a place, in metres east and
## north, leaving out those too old to go by; or an empty dictionary.
func nearest_enemy(place: Vector2) -> Dictionary:
	var best := {}
	var least := INF
	for report: Dictionary in enemies:
		if str(report.get("now", "none")) == "none":
			continue
		var d := place.distance_to(Vector2(float(report.get("x", 0)), float(report.get("y", 0))))
		if d < least:
			least = d
			best = report
	return best


## Takes in a clock. The world runs once it has begun. An older server
## doesn't say that, but its world runs while its clock moves: one that
## stays put for more than a second and a half of real time is not running.
func _take_clock(next: Dictionary, received_ms: int) -> void:
	var before := float(clock.get("now", 0))
	var after := float(next.get("now", 0))
	if next.has("begun"):
		_running = bool(next.begun)
	elif after > before:
		_running = true
	elif received_ms - _clock_at_ms >= 1500:
		_running = false
	clock = next
	_clock_at_ms = received_ms


func _index() -> void:
	_unit_at.clear()
	for i in units.size():
		_unit_at[str(units[i].get("id", ""))] = i
	_enemy_at.clear()
	for i in enemies.size():
		_enemy_at[str(enemies[i].get("label", ""))] = i


## Adds log entries after the last one held, and gives back the new ones.
## Numbers missing between them count as lost.
func _add_entries(new_entries: Array) -> Array:
	var added := []
	for entry: Dictionary in new_entries:
		var seq := int(entry.get("seq", 0))
		if seq <= last_seq:
			continue
		lost_entries += seq - last_seq - 1
		last_seq = seq
		entries.append(entry)
		added.append(entry)
	return added
