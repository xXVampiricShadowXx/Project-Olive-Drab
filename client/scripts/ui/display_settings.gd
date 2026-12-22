# SPDX-License-Identifier: AGPL-3.0-or-later
## How the client fills the screen: how big its text is, with everything
## else on the screen in step, and whether it takes the whole screen. The
## player's choices are kept on this computer.
##
## Unless the player picks a text size, it follows the screen's own
## scale, as the system gives it: a sharp screen set to 150% shows the
## client at 150%.
class_name DisplaySettings
extends RefCounted

## A setting changed, or what fits the window did.
signal changed

const PATH := "user://display.cfg"
## The text sizes on offer, as shares of the smallest.
const SIZES: Array[float] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]
## The room the panels need to stand side by side, in the client's own
## units: a text size that leaves less does not fit the window, and the
## window gets no smaller than this at the smallest size.
const ROOM := Vector2(1280.0, 680.0)

## The text size the player picked, one of [constant SIZES], or 0 to
## follow the screen.
var picked := 0.0
## Whether the client takes the whole screen.
var full_screen := false

var _path := PATH
var _window: Window
## How the window was before it took the whole screen.
var _mode_before := Window.MODE_MAXIMIZED


func _init(path := PATH) -> void:
	_path = path
	var config := ConfigFile.new()
	# No file yet is nothing picked yet.
	if config.load(_path) != OK:
		return
	picked = float(config.get_value("display", "text_size", 0.0))
	if picked not in SIZES:
		picked = 0.0
	full_screen = bool(config.get_value("display", "full_screen", false))


## Fits a window to the settings now, and whenever its size changes.
func apply_to(window: Window) -> void:
	_window = window
	window.min_size = Vector2i(ROOM)
	window.size_changed.connect(_fit)
	window.dpi_changed.connect(_fit)
	if full_screen:
		window.mode = Window.MODE_FULLSCREEN
	_fit()


## Picks a text size, one of [constant SIZES], or 0 to follow the
## screen.
func pick(text_size: float) -> void:
	picked = text_size
	_fit()
	_save()
	changed.emit()


## Picks the next text size up, or down, from the one on show. It stops
## at the smallest, and at the biggest that fits.
func step(up: bool) -> void:
	var at := SIZES.find(size_now())
	pick(SIZES[clampi(at + (1 if up else -1), 0, SIZES.find(biggest_for(_window_size())))])


## Takes the whole screen, or gives it back.
func toggle_full_screen() -> void:
	full_screen = not takes_whole_screen()
	if _window != null:
		if full_screen:
			_mode_before = _window.mode
			_window.mode = Window.MODE_FULLSCREEN
		else:
			_window.mode = Window.MODE_MAXIMIZED if _mode_before == Window.MODE_FULLSCREEN else _mode_before
	_save()
	changed.emit()


## Whether the window takes the whole screen now, however it came to: on
## macOS, the window's own green button does it too.
func takes_whole_screen() -> bool:
	if _window == null or DisplayServer.get_name() == "headless":
		return full_screen
	return _window.mode in [Window.MODE_FULLSCREEN, Window.MODE_EXCLUSIVE_FULLSCREEN]


## The text size on show: the one picked, or the screen's, as far as the
## window has room for it.
func size_now() -> float:
	return size_for(_window_size(), picked if picked > 0.0 else screen_scale())


## The biggest of [constant SIZES] that is no more than `wanted` and fits
## a window of this size in pixels.
static func size_for(window_px: Vector2, wanted: float) -> float:
	var best := SIZES[0]
	for text_size in SIZES:
		# A hair of leeway: a screen may give 1.4999 for 150%.
		if text_size <= minf(wanted + 0.01, biggest_for(window_px)):
			best = text_size
	return best


## The biggest of [constant SIZES] that fits a window of this size in
## pixels.
static func biggest_for(window_px: Vector2) -> float:
	var best := SIZES[0]
	for text_size in SIZES:
		if window_px.x / text_size >= ROOM.x and window_px.y / text_size >= ROOM.y:
			best = text_size
	return best


## The scale the system shows this screen at: 1.5 for one set to 150%.
static func screen_scale() -> float:
	match OS.get_name():
		"Windows":
			# Windows gives a screen's scale as its dots an inch: 96 for
			# 100%.
			return DisplayServer.screen_get_dpi() / 96.0
		"macOS":
			return DisplayServer.screen_get_scale()
	if DisplayServer.get_name() == "Wayland":
		return DisplayServer.screen_get_scale()
	# X11 gives no scale, so go by the screen, as Godot's editor does.
	var screen := DisplayServer.screen_get_size()
	var least := mini(screen.x, screen.y)
	if least >= 1400 and DisplayServer.screen_get_dpi() >= 192:
		return 2.0
	return 1.5 if least >= 1700 else 1.0


## A text size as people read it, such as `125%`.
static func size_text(text_size: float) -> String:
	return "%d%%" % roundi(text_size * 100.0)


## Fits the client's own units to the window.
func _fit() -> void:
	if _window == null:
		return
	var now := size_now()
	if not is_equal_approx(_window.content_scale_factor, now):
		_window.content_scale_factor = now
		changed.emit()


func _window_size() -> Vector2:
	return Vector2(_window.size) if _window != null else ROOM


func _save() -> void:
	var config := ConfigFile.new()
	config.set_value("display", "text_size", picked)
	config.set_value("display", "full_screen", full_screen)
	var error := config.save(_path)
	if error != OK:
		push_warning("Could not keep the display settings in %s: %s." % [_path, error_string(error)])
