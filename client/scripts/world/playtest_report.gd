# SPDX-License-Identifier: AGPL-3.0-or-later
## The few facts the player can volunteer. Build a new object, never send a
## snapshot, log text, world or seat name, paths, order intent or credentials.
class_name PlaytestReport
extends RefCounted

const NAMES := {
	"Sejny, a whole day": "day",
	"Sejny, a week": "week",
	"Sejny, movement test": "movement",
	"Sejny, contact test": "contact",
}
const STRENGTH := ["fresh", "pressured", "depleted", "broken"]
const MAX_MARKS := 3
const FINDINGS := ["bug", "confusing", "balance"]
const KINDS := ["result", "bug", "confusing", "balance", "idea", "good"]
const NOTE_LIMIT := 600


## SOURCE.txt travels with each official package. Read only the first
## line and send only a commit id, even if somebody has edited the file.
static func build_id() -> String:
	var file := FileAccess.open(LocalWorld.home().path_join("SOURCE.txt"), FileAccess.READ)
	if file != null:
		var found := RegEx.create_from_string(" from commit ([0-9a-f]{40})[.]$").search(file.get_line())
		if found != null:
			return found.get_string(1)
	return "development"


## Save a pointer into this side's own log and a small amount of typed
## context. A mark made between events must keep the time of the keypress.
static func mark(state: WorldState, selected: String, at := -1, seq := -1) -> Dictionary:
	if at < 0:
		at = floori(state.now(Time.get_ticks_msec()))
	if seq < 0:
		seq = state.last_seq
	var saved := {"at": at, "seq": seq}
	var known := RegEx.create_from_string("^[NR][0-9]{1,4}$")
	if known.search(selected) != null:
		saved.unit = selected
	var changes: Array[Dictionary] = []
	# Only the most recent exchange. Never carry an old fight into a
	# report about a different part of the day.
	var end := mini(state.entries.size(), seq)
	while end > 0 and int(state.entries[end - 1].seq) > seq:
		end -= 1
	for i in range(end - 1, maxi(-1, end - 65), -1):
		var entry: Dictionary = state.entries[i]
		if at - int(entry.get("at", 0)) > 900:
			break
		var event: Dictionary = entry.get("event", {})
		if event.get("type") == "exchange_rolled":
			saved.contact = int(event.contact)
			saved.exchange = int(event.number)
			var related := []
			for change in changes:
				if change.contact == saved.contact and related.size() < 4:
					change.erase("contact")
					related.append(change)
			if not related.is_empty():
				saved.changes = related
			break
		if event.get("type") != "consequence":
			continue
		var unit := str(event.get("unit", ""))
		if known.search(unit) == null or (saved.has("unit") and unit != saved.unit):
			continue
		var came: Dictionary = event.get("came", {})
		if came.get("type") in ["no_ground", "losses"] and came.get("from") in STRENGTH and came.get("to") in STRENGTH:
			changes.push_front({
				"unit": unit, "contact": int(event.contact), "seq": int(entry.seq),
				"effect": came.type, "before": came.from, "after": came.to,
			})
	# A few typed actions, never the text, destination or reason for an order.
	var actions := []
	const ACTIONS := ["move_ordered", "hold_ordered", "observe_ordered", "reorganize_ordered", "instructed", "order_waits", "order_resumed"]
	for i in range(end - 1, maxi(-1, end - 161), -1):
		var row: Dictionary = state.entries[i]
		var detail: Dictionary = row.get("event", {})
		var actor := str(detail.get("unit", ""))
		if detail.get("type") in ACTIONS and known.search(actor) != null:
			actions.push_front({"seq": int(row.seq), "unit": actor, "action": detail.type})
			if actions.size() == 3:
				break
	if not actions.is_empty():
		saved.actions = actions
	return saved


static func capture(state: WorldState, solo: bool) -> Dictionary:
	var data := {
		"v": 1, "build": build_id(), "os": OS.get_name(),
		"scenario": NAMES.get(state.world.get("name", ""), "custom"),
		"side": state.side_id(), "solo": solo, "speed": int(state.world.get("speed", 1)),
		"at": floori(state.now(Time.get_ticks_msec())),
	}
	if state.ended() and not state.summary.is_empty():
		var result: Dictionary = state.summary.get("result", {})
		var kept: Dictionary = state.summary.get("kept", {})
		var score := {
			"finish": str(result.get("finish", "unknown")),
			"held": 0, "total": 0, "primary": 0, "primaries": 0, "contested": 0,
			"points": int(kept.get("points", 0)), "of": int(kept.get("of", 0)),
		}
		for tier: Dictionary in result.get("tiers", []):
			score.held += int(tier.get("held", 0))
			score.total += int(tier.get("total", 0))
			if tier.get("tier") == "primary":
				score.primary = int(tier.held)
				score.primaries = int(tier.total)
				score.contested = int(tier.get("contested", 0))
		data.result = score
	return data


## Exactly the context included with the visible category and note.
static func describe(data: Dictionary) -> String:
	var lines := PackedStringArray()
	var title := str(NAMES.find_key(data.scenario)) if data.scenario != "custom" else "Custom scenario"
	lines.append("%s · %s · %s · %s× · %s" % [
		title, str(data.side).to_upper(), "Solo" if data.solo else "Multiplayer",
		data.speed, WorldState.time_text(data.at, true),
	])
	lines.append("%s · Build %s" % [data.os, data.build])
	if data.has("result"):
		var score: Dictionary = data.result
		lines.append("%s · %d/%d primary (%d contested) · %d/%d total · %d/%d strength" % [
			str(score.finish).capitalize(), score.primary, score.primaries, score.contested,
			score.held, score.total, score.points, score.of,
		])
	for saved: Dictionary in data.get("marks", []):
		var line := "%s · log %d" % [WorldState.time_text(saved.at, true), saved.seq]
		if saved.has("unit"):
			line += " · %s" % saved.unit
		if saved.has("contact"):
			line += " · contact %d, exchange %d" % [saved.contact, saved.exchange]
		lines.append(line)
		for action: Dictionary in saved.get("actions", []):
			lines.append("   %d · %s · %s" % [action.seq, action.unit, str(action.action).replace("_", " ")])
		for change: Dictionary in saved.get("changes", []):
			lines.append("   %d · %s · %s · %s → %s" % [
				change.seq, change.unit, str(change.effect).replace("_", " "), change.before, change.after,
			])
	return "\n".join(lines)


static func problem(data: Dictionary) -> String:
	for key in ["steps", "note", "expected"]:
		if str(data.get(key, "")).length() > NOTE_LIMIT:
			return "Keep each answer to %d characters or fewer." % NOTE_LIMIT
	if data.kind == "result" and not data.has("result"):
		return "Choose what you want to report."
	if data.kind in FINDINGS:
		if data.steps.strip_edges().length() < 5:
			return "Tell us what you did so we can try it too."
		if data.note.strip_edges().length() < 5:
			return "Tell us what actually happened."
		if data.expected.strip_edges().length() < 5:
			return "Tell us what you expected instead."
	elif data.kind == "idea" and data.note.strip_edges().length() < 5:
		return "Describe the change you have in mind."
	elif data.kind == "good" and data.note.strip_edges().length() < 5:
		return "Tell us what worked well."
	return ""
