# SPDX-License-Identifier: AGPL-3.0-or-later
## The seats this player has taken, kept on this computer so that they
## can take each again without an invite code: the server's address, the
## seat and world's names, and the token the server gave for the seat.
##
## A token is as good as the invite code was, so it stays in the player's
## own folder for the game (Godot's `user://`), and nowhere else.
class_name SeatStore
extends RefCounted

const PATH := "user://seats.cfg"

var _path := PATH
var _config := ConfigFile.new()


func _init(path := PATH) -> void:
	_path = path
	# No file yet is no seats yet.
	_config.load(_path)


## The seats kept, the one used last first: each with `key`, `address`,
## `token`, `seat`, `side`, `world`, `player` and `used`, a Unix time.
func seats() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for key in _config.get_sections():
		var seat := {"key": key}
		for field in _config.get_section_keys(key):
			seat[field] = _config.get_value(key, field)
		if seat.has("address") and seat.has("token"):
			out.append(seat)
	out.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return int(a.get("used", 0)) > int(b.get("used", 0)))
	return out


## Keeps a seat's token, or marks a seat kept before as used now.
func remember(address: String, token: String, seat: Dictionary, world: String, player: String) -> void:
	var key := _key(address, str(seat.get("name", "")))
	_config.set_value(key, "address", address)
	if token != "":
		_config.set_value(key, "token", token)
	_config.set_value(key, "seat", str(seat.get("name", "")))
	_config.set_value(key, "side", str(seat.get("side", "")))
	_config.set_value(key, "world", world)
	_config.set_value(key, "player", player)
	_config.set_value(key, "used", int(Time.get_unix_time_from_system()))
	_save()


## Forgets a seat, such as one whose token the server no longer takes.
func forget(key: String) -> void:
	if _config.has_section(key):
		_config.erase_section(key)
		_save()


## The token kept for a seat at an address, or empty.
func token_for(address: String, seat_name: String) -> String:
	return str(_config.get_value(_key(address, seat_name), "token", ""))


## A seat's section in the file: a digest of the address and the seat's
## name, since an address may hold characters a section name may not.
func _key(address: String, seat_name: String) -> String:
	return "seat-" + ("%s\n%s" % [address, seat_name]).sha256_text().substr(0, 16)


func _save() -> void:
	var error := _config.save(_path)
	if error != OK:
		push_warning("Could not keep the seat in %s: %s" % [_path, error_string(error)])
