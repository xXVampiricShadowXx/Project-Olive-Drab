# SPDX-License-Identifier: AGPL-3.0-or-later
## The player's time in a world: taking a seat, keeping what the side
## knows up to date, and taking the seat again with its token when the
## connection is lost, for as long as the player stays.
class_name Session
extends Node

## Where the session stands, in words, for the player.
signal status_changed(text: String)
## The first snapshot came: the world can be shown.
signal joined
## The side's view changed: `what` is [method WorldState.take_update]'s
## answer, or after a new snapshot, `all` and the new log `entries` it
## brought.
signal changed(what: Dictionary)
## The session is over, and will not try again: the server refused the
## seat, or the first connection failed.
signal left(reason: String)
## The answer to an order sent with [method send_order].
signal order_answered(reference: int, taken: bool, text: String)
## The answer to a question asked with [method ask_preview]: the preview,
## or, with an empty one, the reason there is none.
signal preview_answered(reference: int, preview: Dictionary, reason: String)

## How long to wait before each try to take the seat again, in seconds;
## the last for every try after.
const RETRY_SECONDS: Array[float] = [1.0, 2.0, 5.0, 10.0, 30.0]

var state := WorldState.new()
## Whether the seat is held now.
var connected := false
var address := ""
var player := ""
## The token that takes the seat again.
var token := ""
var world_name := ""
## Saved seats; none are kept when it is null.
var store: SeatStore

var _link: WorldLink
var _retry: Timer
var _tries := 0
var _ever_joined := false


func _ready() -> void:
	_link = WorldLink.new()
	_link.name = "Link"
	add_child(_link)
	_link.status_changed.connect(status_changed.emit)
	_link.welcomed.connect(_on_welcomed)
	_link.seated.connect(_on_seated)
	_link.snapshot_received.connect(_on_snapshot)
	_link.update_received.connect(_on_update)
	_link.order_answered.connect(order_answered.emit)
	_link.preview_answered.connect(preview_answered.emit)
	_link.ended.connect(_on_ended)
	_retry = Timer.new()
	_retry.one_shot = true
	_retry.timeout.connect(_open_with_token)
	add_child(_retry)


## Takes a seat with an invite code from the host.
func join_with_invite(server_address: String, invite: String, player_name: String) -> void:
	_start(server_address, "", player_name)
	var join := {"invite": invite.strip_edges().to_upper()}
	if player != "":
		join["player"] = player
	_link.open(address, join)


## Takes a seat again with its token.
func join_with_token(server_address: String, seat_token: String, player_name := "") -> void:
	_start(server_address, seat_token, player_name)
	_open_with_token()


## Leaves the seat. The world runs on without the player.
func leave() -> void:
	_retry.stop()
	_link.close()
	connected = false


## Sends an order, and gives back the number its answer will carry, or 0
## while the seat is not held.
func send_order(order: Dictionary) -> int:
	return _link.send_order(order) if connected else 0


## Asks what an order would do, without giving it, and gives back the
## number the answer will carry, or 0 while the seat is not held or when
## the server does not take the question.
func ask_preview(order: Dictionary) -> int:
	return _link.ask_preview(order) if connected and state.takes.has("preview") else 0


func _start(server_address: String, seat_token: String, player_name: String) -> void:
	leave()
	state = WorldState.new()
	address = WorldLink.normalised(server_address)
	token = seat_token
	player = player_name.strip_edges()
	world_name = ""
	_tries = 0
	_ever_joined = false


func _open_with_token() -> void:
	var join := {"token": token, "log_after": state.last_seq}
	if player != "":
		join["player"] = player
	_link.open(address, join)


func _on_welcomed(message: Dictionary) -> void:
	world_name = str(message.get("world", ""))
	state.takes = message.get("takes", [])


func _on_seated(seat: Dictionary, new_token: String) -> void:
	if new_token != "":
		token = new_token
	state.seat = seat
	_tries = 0
	if store != null and token != "":
		store.remember(address, token, seat, world_name, player)


func _on_snapshot(snapshot: Dictionary) -> void:
	var added := state.take_snapshot(snapshot, Time.get_ticks_msec())
	connected = true
	status_changed.emit("Seated as %s." % str(state.seat.get("name", "a player")))
	if _ever_joined:
		changed.emit({"all": true, "entries": added})
	else:
		_ever_joined = true
		joined.emit()


func _on_update(update: Dictionary) -> void:
	changed.emit(state.take_update(update, Time.get_ticks_msec()))


func _on_ended(reason: String, refused: bool) -> void:
	connected = false
	if refused or not _ever_joined:
		left.emit(reason)
		return
	# Lost: take the seat again with its token, waiting longer each time.
	var wait: float = RETRY_SECONDS[mini(_tries, RETRY_SECONDS.size() - 1)]
	_tries += 1
	status_changed.emit("%s Trying again in %d s." % [reason, int(wait)])
	_retry.start(wait)
