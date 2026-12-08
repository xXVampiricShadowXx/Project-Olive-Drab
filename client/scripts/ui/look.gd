# SPDX-License-Identifier: AGPL-3.0-or-later
## How the client's panels look, in one place: their background, their
## headings, and the colours of their text.
class_name Look
extends RefCounted

const BACKGROUND := Color(0.11, 0.12, 0.11, 0.96)
const TEXT := Color(0.92, 0.92, 0.88)
const DIM := Color(0.68, 0.68, 0.64)
const HEADING := Color(0.78, 0.84, 0.7)
const ERROR := Color("#ff8a75")
## Log entries: a contact report, and what both sides read.
const CONTACT := Color("#ffb070")
const PUBLIC := Color(0.75, 0.8, 0.88)


## A panel's background, with room round what it holds.
static func panel(margin := 10.0) -> StyleBoxFlat:
	var box := StyleBoxFlat.new()
	box.bg_color = BACKGROUND
	box.set_content_margin_all(margin)
	return box


## A heading over part of a panel.
static func heading(text: String, font_size := 15) -> Label:
	var made := Label.new()
	made.text = text
	made.add_theme_font_size_override("font_size", font_size)
	made.add_theme_color_override("font_color", HEADING)
	return made


## A line of text.
static func label(text := "", font_size := 15, colour := TEXT) -> Label:
	var made := Label.new()
	made.text = text
	made.add_theme_font_size_override("font_size", font_size)
	made.add_theme_color_override("font_color", colour)
	return made
