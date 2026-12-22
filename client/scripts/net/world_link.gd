# SPDX-License-Identifier: AGPL-3.0-or-later
## A connection to a world server, by WebSocket, as the protocol
## (docs/reference/protocol.md) describes: `hello`, then `join`, then the
## server's snapshot and updates, the seat's orders, and its questions of
## what an order would do.
##
## It only carries messages: it reads each one from the server and says
## so by a signal, and it writes the client's. What they mean is for
## [WorldState] and the screens.
class_name WorldLink
extends Node

## Where the connection stands, in words, for the player.
signal status_changed(text: String)
## The server speaks the client's version: its `server` and `world`.
signal welcomed(message: Dictionary)
## The client has a seat; `token` is empty unless an invite claimed it.
signal seated(seat: Dictionary, token: String)
signal snapshot_received(snapshot: Dictionary)
signal update_received(update: Dictionary)
## The answer to an order: taken, with the order's name, or refused,
## with the reason.
signal order_answered(reference: int, taken: bool, text: String)
## The answer to a question of what an order would do: the `preview`, or,
## with an empty one, the reason there is none.
signal preview_answered(reference: int, preview: Dictionary, reason: String)
## The connection ended: the server refused it, it was lost, or it was
## closed. `reason` says which, in words. `refused` is true when the
## server refused it, so trying again the same way will not help.
signal ended(reason: String, refused: bool)

## The protocol's version this client speaks.
const PROTOCOL := 1
## The port a world server uses unless its host picks another.
const PORT := 7820
## The largest message the client takes: a snapshot of a long-running
## world carries its whole log.
const LARGEST_MESSAGE := 32 << 20
## The close codes the server ends a connection with: going away when it
## stops, so the client may come back later; refusing the connection for
## good otherwise, with the reason it also sent in `refused`.
const CLOSE_GOING_AWAY := 1001
const CLOSE_REFUSED := 1008

enum Phase { IDLE, CONNECTING, GREETING, JOINING, SEATED, ENDED }

var phase := Phase.IDLE
## The address the link connects to, such as `ws://127.0.0.1:7820`.
var address := ""
var _socket: WebSocketPeer
var _join := {}
var _next_ref := 1
var _end_reason := ""
var _refused := false


## Connects to a server and takes a seat: `join` holds the `join`
## message's fields, `invite` or `token`, and `player` and `log_after`
## if wanted.
func open(server_address: String, join: Dictionary) -> void:
	close()
	address = normalised(server_address)
	_join = join.duplicate()
	_join["type"] = "join"
	_socket = WebSocketPeer.new()
	_socket.inbound_buffer_size = LARGEST_MESSAGE
	_socket.max_queued_packets = 4096
	_end_reason = ""
	_refused = false
	var error := _socket.connect_to_url(address)
	if error != OK:
		phase = Phase.ENDED
		ended.emit("Could not connect to %s: %s." % [address, error_string(error)], false)
		return
	phase = Phase.CONNECTING
	status_changed.emit("Connecting to %s…" % address)


## Closes the connection, if there is one, without a signal.
func close() -> void:
	if _socket != null and phase != Phase.IDLE and phase != Phase.ENDED:
		_socket.close(1000, "The player left.")
	phase = Phase.IDLE


## Sends an order for one of the seat's units, and gives back the
## number its answer will carry, or 0 if the link is not seated.
func send_order(order: Dictionary) -> int:
	return _send_with_order("order", order)


## Asks what an order would do, without giving it, and gives back the
## number the answer will carry, or 0 if the link is not seated. Only a
## server whose `welcome` takes `preview` knows the question.
func ask_preview(order: Dictionary) -> int:
	return _send_with_order("preview", order)


## An address as the player typed it, made whole: `ws://` in front if it
## has no scheme, and the usual port if it names none.
static func normalised(typed: String) -> String:
	var text := typed.strip_edges()
	if not text.contains("://"):
		text = "ws://" + text
	var rest := text.get_slice("://", 1)
	var host := rest.get_slice("/", 0)
	# An address of IPv6 is in brackets, and has colons of its own.
	var has_port := host.contains("]:") if host.begins_with("[") else host.contains(":")
	if not has_port and host != "":
		text = text.replace("://" + host, "://%s:%d" % [host, PORT])
	return text


func _process(_delta: float) -> void:
	if phase == Phase.IDLE or phase == Phase.ENDED:
		return
	_socket.poll()
	var state := _socket.get_ready_state()
	if state == WebSocketPeer.STATE_OPEN and phase == Phase.CONNECTING:
		phase = Phase.GREETING
		var version := str(ProjectSettings.get_setting("application/config/version", "0"))
		_send({"type": "hello", "protocol": PROTOCOL, "client": "olive-drab-client %s" % version})
		status_changed.emit("Connected to %s." % address)
	# Reads what came, even while the connection closes: the server's last
	# word, such as `refused`, comes just before it closes. Nothing after
	# a message that ends the connection counts.
	while _end_reason == "" and _socket.get_available_packet_count() > 0:
		_receive(_socket.get_packet().get_string_from_utf8())
	if state == WebSocketPeer.STATE_CLOSED:
		_finish()


func _finish() -> void:
	var was := phase
	phase = Phase.ENDED
	var reason := _end_reason
	var code := _socket.get_close_code()
	var said := _socket.get_close_reason()
	# The close frame says why the server ended the connection, even when
	# the `refused` just ahead of it came in the same read and was lost
	# with the connection.
	if code == CLOSE_GOING_AWAY:
		reason = "The server stopped."
		_refused = false
	elif code == CLOSE_REFUSED:
		_refused = true
		if reason == "":
			reason = "The server refused: %s" % said
	elif reason == "":
		if was == Phase.CONNECTING:
			reason = "Could not reach the server at %s." % address
		elif code == -1:
			reason = "The connection to the server was lost."
		else:
			reason = "The server closed the connection."
			if said != "":
				reason += " It said: %s" % said
	ended.emit(reason, _refused)


## Sends a message about an order, and gives back the number its answer
## will carry, or 0 if the link is not seated.
func _send_with_order(type: String, order: Dictionary) -> int:
	if phase != Phase.SEATED:
		return 0
	var reference := _next_ref
	_next_ref += 1
	_send({"type": type, "ref": reference, "order": order})
	return reference


func _send(message: Dictionary) -> void:
	_socket.send_text(JSON.stringify(message))


func _receive(text: String) -> void:
	var parsed: Variant = JSON.parse_string(text)
	if typeof(parsed) != TYPE_DICTIONARY:
		_fail("The server sent a message the client cannot read.")
		return
	var message: Dictionary = parsed
	match str(message.get("type", "")):
		"welcome":
			welcomed.emit(message)
			phase = Phase.JOINING
			_send(_join)
		"refused":
			_end_reason = "The server refused: %s" % str(message.get("reason", "no reason given"))
			_refused = true
		"seated":
			phase = Phase.SEATED
			seated.emit(message.get("seat", {}), str(message.get("token", "")))
		"snapshot":
			snapshot_received.emit(message)
		"update":
			update_received.emit(message)
		"order_taken":
			order_answered.emit(int(message.get("ref", 0)), true, str(message.get("order", "")))
		"order_refused":
			order_answered.emit(int(message.get("ref", 0)), false, str(message.get("reason", "")))
		"preview":
			preview_answered.emit(int(message.get("ref", 0)), message.get("preview", {}), "")
		"preview_refused":
			preview_answered.emit(int(message.get("ref", 0)), {}, str(message.get("reason", "")))
		_:
			# A message of a kind the client does not know: a later server
			# may send more than this client reads, so pass over it.
			pass


func _fail(reason: String) -> void:
	_end_reason = reason
	_socket.close(1002, reason)
