# SPDX-License-Identifier: AGPL-3.0-or-later
## How the client's panels look, in one place: the sizes and colours of
## their text, their backgrounds, and the theme their buttons, lists and
## menus share.
##
## Sizes are in the client's own units. The text size the player picks
## ([DisplaySettings]) scales them all, with everything else on the
## screen.
class_name Look
extends RefCounted

## Text sizes: what the player reads, the smaller print beside it, and
## headings.
const BODY := 16
const SMALL := 14
const HEADING_SIZE := 17

## How wide a scroll bar is. A list of text that scrolls keeps this much
## free for its bar at all times: text that wrapped anew whenever the bar
## came or went would leave empty lines behind.
const SCROLL_BAR := 8

const BACKGROUND := Color(0.11, 0.12, 0.11, 0.96)
## Behind menus and tips, which open over panels.
const MENU := Color(0.17, 0.185, 0.165)
const TEXT := Color(0.94, 0.94, 0.9)
const DIM := Color(0.72, 0.73, 0.68)
const HEADING := Color(0.78, 0.86, 0.68)
const GOOD := Color("#9fd87c")
const ERROR := Color("#ff8a75")
## Log entries: a contact report, and what both sides read.
const CONTACT := Color("#ffb070")
const PUBLIC := Color(0.76, 0.82, 0.92)
## The edge of a contact's card while nothing in it waits on the player,
## and what is known of the enemy.
const CALM := Color("#8a6a4a")
const HOSTILE := Color("#ffa3a3")

## A button's colours: at rest, under the pointer, and pressed or chosen.
const BUTTON := Color(0.21, 0.23, 0.2)
const BUTTON_HOVER := Color(0.28, 0.31, 0.26)
const BUTTON_CHOSEN := Color(0.33, 0.42, 0.22)

static var _theme: Theme
static var _breaks: RegEx


## A panel's background, with room round what it holds.
static func panel(margin := 10.0) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = BACKGROUND
	box.set_content_margin_all(margin)
	return box


## A card's background: a panel with an edge down its left, in a colour
## that says what kind of card it is.
static func card(colour: Color) -> StyleBoxFlat:
	var box := panel(8.0)
	box.border_width_left = 4
	box.border_color = colour
	return box


## A heading over part of a panel.
static func heading(text: String, font_size := HEADING_SIZE) -> Label:
	var made := Label.new()
	made.text = text
	made.add_theme_font_size_override("font_size", font_size)
	made.add_theme_color_override("font_color", HEADING)
	return made


## A line of text.
static func label(text := "", font_size := BODY, colour := TEXT) -> Label:
	var made := Label.new()
	made.text = text
	made.add_theme_font_size_override("font_size", font_size)
	made.add_theme_color_override("font_color", colour)
	return made


## Text that runs over as many lines as it needs.
static func paragraph(text := "", font_size := BODY, colour := TEXT) -> Label:
	var made := label(text, font_size, colour)
	made.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	return made


## Text whose times, distances and grid references stay on one line each,
## for a paragraph that runs over several: `6 min 20 s` or `FE 5372 9802`
## is not broken in the middle.
static func unbroken(text: String) -> String:
	if _breaks == null:
		_breaks = RegEx.create_from_string("(?<=\\d) (?=(?:h|min|s|m|km)\\b)|(?<=\\bmin|\\bh) (?=\\d)|(?<=\\b[A-Z]{2}) (?=\\d{3,4}\\b)|(?<=\\b\\d{4}|\\b\\d{3}) (?=\\d{3,4}\\b)|(?<=\\bD\\d) (?=\\d\\d:)")
	return _breaks.sub(text, "\u00a0", true)


## A button that leaves the keyboard's focus alone, so that keys still
## reach the map.
static func button(text: String, tip := "") -> Button:
	var made := Button.new()
	made.text = text
	made.tooltip_text = tip
	made.focus_mode = Control.FOCUS_NONE
	return made


## Makes a button stand out: the one that does what the panel is for.
static func make_main(made: Button) -> void:
	made.add_theme_stylebox_override("normal", _button_box(BUTTON_CHOSEN))
	made.add_theme_stylebox_override("hover", _button_box(BUTTON_CHOSEN.lightened(0.12)))


## Makes a button like the others again, after [method make_main].
static func make_plain(made: Button) -> void:
	made.remove_theme_stylebox_override("normal")
	made.remove_theme_stylebox_override("hover")


## Makes a button small, for a row of choices beside something bigger.
static func make_small(made: Button) -> void:
	made.add_theme_font_size_override("font_size", SMALL)
	for state: String in ["normal", "hover", "pressed", "hover_pressed", "disabled"]:
		var box := theme().get_stylebox(state, "Button").duplicate() as StyleBoxFlat
		box.content_margin_left = 6.0
		box.content_margin_right = 6.0
		box.content_margin_top = 2.0
		box.content_margin_bottom = 2.0
		made.add_theme_stylebox_override(state, box)


## The theme each panel gives what it holds.
static func theme() -> Theme:
	if _theme != null:
		return _theme
	_theme = Theme.new()
	_theme.default_font_size = BODY
	for type: String in ["Button", "OptionButton", "MenuButton"]:
		_theme.set_stylebox("normal", type, _button_box(BUTTON))
		_theme.set_stylebox("hover", type, _button_box(BUTTON_HOVER))
		_theme.set_stylebox("pressed", type, _button_box(BUTTON_CHOSEN))
		_theme.set_stylebox("hover_pressed", type, _button_box(BUTTON_CHOSEN.lightened(0.12)))
		_theme.set_stylebox("disabled", type, _button_box(Color(BUTTON, 0.45)))
		_theme.set_color("font_color", type, TEXT)
		_theme.set_color("font_hover_color", type, Color.WHITE)
		_theme.set_color("font_pressed_color", type, Color.WHITE)
		_theme.set_color("font_hover_pressed_color", type, Color.WHITE)
		_theme.set_color("font_disabled_color", type, Color(DIM, 0.55))
	for state: String in ["selected", "selected_focus", "hovered_selected", "hovered_selected_focus"]:
		_theme.set_stylebox(state, "ItemList", _button_box(BUTTON_CHOSEN))
	_theme.set_stylebox("hovered", "ItemList", _button_box(BUTTON_HOVER))
	var menu := panel(6.0)
	menu.bg_color = MENU
	menu.set_corner_radius_all(4)
	menu.border_color = BUTTON_HOVER
	menu.set_border_width_all(1)
	_theme.set_stylebox("panel", "PopupMenu", menu)
	_theme.set_stylebox("hover", "PopupMenu", _button_box(BUTTON_HOVER))
	_theme.set_color("font_color", "PopupMenu", TEXT)
	_theme.set_color("font_disabled_color", "PopupMenu", Color(DIM, 0.55))
	_theme.set_color("font_separator_color", "PopupMenu", HEADING)
	_theme.set_color("font_color", "LineEdit", TEXT)
	_theme.set_color("font_placeholder_color", "LineEdit", Color(DIM, 0.7))
	_theme.set_color("font_color", "TooltipLabel", TEXT)
	var tip := panel(8.0)
	tip.bg_color = MENU
	tip.set_corner_radius_all(4)
	tip.border_color = BUTTON_HOVER
	tip.set_border_width_all(1)
	_theme.set_stylebox("panel", "TooltipPanel", tip)
	return _theme


static func _button_box(colour: Color) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = colour
	box.set_corner_radius_all(4)
	box.content_margin_left = 10.0
	box.content_margin_right = 10.0
	box.content_margin_top = 5.0
	box.content_margin_bottom = 5.0
	return box
