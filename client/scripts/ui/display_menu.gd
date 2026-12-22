# SPDX-License-Identifier: AGPL-3.0-or-later
## The button that opens the display's menu: how big the text is, and
## whether the client takes the whole screen.
class_name DisplayMenu
extends MenuButton

## The menu's rows, by number: following the screen's scale, taking the
## whole screen, and from [constant FIRST_SIZE] on, a text size each.
const FOLLOW_SCREEN := 0
const FULL_SCREEN := 1
const FIRST_SIZE := 10

var settings: DisplaySettings


func _ready() -> void:
	text = "Display"
	tooltip_text = "Text size, and full screen."
	flat = false
	focus_mode = FOCUS_NONE
	about_to_popup.connect(_fill)
	get_popup().id_pressed.connect(_on_row)


## Writes the menu's rows as the settings stand now.
func _fill() -> void:
	var menu := get_popup()
	menu.clear()
	if settings == null:
		return
	menu.add_separator("Text size")
	var window := Vector2(get_window().size)
	var follows := DisplaySettings.size_for(window, DisplaySettings.screen_scale())
	menu.add_radio_check_item("As the screen is set: %s" % DisplaySettings.size_text(follows), FOLLOW_SCREEN)
	menu.set_item_checked(menu.get_item_index(FOLLOW_SCREEN), settings.picked == 0.0)
	var biggest := DisplaySettings.biggest_for(window)
	for i in DisplaySettings.SIZES.size():
		var text_size := DisplaySettings.SIZES[i]
		var id := FIRST_SIZE + i
		menu.add_radio_check_item(DisplaySettings.size_text(text_size), id)
		var row := menu.get_item_index(id)
		menu.set_item_checked(row, settings.picked == text_size)
		if text_size > biggest:
			menu.set_item_disabled(row, true)
			menu.set_item_tooltip(row, "The window is too small for text this big.")
	menu.add_separator("Window")
	menu.add_check_item("Full screen (F11)", FULL_SCREEN)
	menu.set_item_checked(menu.get_item_index(FULL_SCREEN), settings.takes_whole_screen())


func _on_row(id: int) -> void:
	if settings == null:
		return
	match id:
		FOLLOW_SCREEN:
			settings.pick(0.0)
		FULL_SCREEN:
			settings.toggle_full_screen()
		_:
			settings.pick(DisplaySettings.SIZES[id - FIRST_SIZE])
