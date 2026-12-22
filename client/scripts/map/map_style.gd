# SPDX-License-Identifier: AGPL-3.0-or-later
## How the map looks: the colours and widths of its lines and markers.
## They follow the map builder's preview, so the two look alike; the
## ground's own colours come from the map's files.
class_name MapStyle
extends RefCounted

## A road's look: its casing and fill colours, the width it has when the
## map gives none, in metres, and the least width it is drawn at, in
## screen pixels, so it shows when the map is far off. Tracks and paths
## have no casing.
const ROADS := {
	"trunk": [Color("#7a2e12"), Color("#e8743b"), 9.0, 4.0],
	"main": [Color("#8a4a10"), Color("#f2a541"), 8.0, 3.4],
	"collector": [Color("#7d6a1c"), Color("#f7dc6f"), 7.0, 2.8],
	"local": [Color("#5a5a5a"), Color("#ffffff"), 6.0, 2.0],
	"access": [Color("#6b6b6b"), Color("#ffffff"), 5.0, 1.4],
	"internal": [Color(0, 0, 0, 0), Color("#8c7764"), 3.5, 1.0],
	"ride": [Color(0, 0, 0, 0), Color("#7d8f5d"), 3.0, 0.8],
	"alley": [Color(0, 0, 0, 0), Color("#6f5f50"), 2.0, 0.8],
	"cycleway": [Color(0, 0, 0, 0), Color("#6f5f50"), 2.0, 0.8],
	"path": [Color(0, 0, 0, 0), Color("#6f5f50"), 1.5, 0.8],
}
## Roads drawn dashed.
const DASHED := ["ride", "alley", "cycleway", "path"]
## The order roads are drawn in, the biggest last, on top.
const ROAD_ORDER := [
	"path", "cycleway", "alley", "ride", "internal", "access", "local", "collector", "main", "trunk"
]
## A casing's width beyond the road's, in screen pixels on each side.
const CASING_PX := 1.0

## Watercourses: colour, width in metres when the map gives none, least
## width in screen pixels.
const WATER := {
	"ditch": [Color(0.5, 0.69, 0.86, 0.8), 1.0, 0.7],
	"stream": [Color("#4f93d2"), 2.0, 1.2],
	"river": [Color("#2f78c4"), 8.0, 2.0],
}
const WATER_ORDER := ["ditch", "stream", "river"]
## How close the map must be, in screen pixels to a metre, for ditches to
## show.
const DITCHES_FROM := 0.2

## Barriers, drawn only close up: colour and width in screen pixels.
const BARRIERS := {
	"hedge": [Color(0.31, 0.5, 0.24, 0.9), 1.6],
	"tree_row": [Color(0.27, 0.45, 0.2, 0.9), 1.6],
	"wall": [Color(0.35, 0.33, 0.3, 0.9), 1.2],
	"escarpment": [Color(0.45, 0.35, 0.25, 0.8), 1.0],
	"embankment": [Color(0.5, 0.42, 0.3, 0.7), 1.0],
	"cutting": [Color(0.5, 0.42, 0.3, 0.7), 1.0],
	"levee": [Color(0.4, 0.45, 0.55, 0.8), 1.2],
}

## Buildings: fill and outline.
const BUILDING := Color8(118, 104, 96)
const BUILDING_EDGE := Color8(70, 60, 55)

## Bridges and footbridges: the deck's colour, and how much wider than
## the road it is, in screen pixels on each side.
const BRIDGE := Color("#111111")
const BRIDGE_PX := 2.0
## A ford's ring.
const FORD := Color("#2f78c4")

## The 1 km grid, and the edge between 100 km squares.
const GRID := Color(0.12, 0.16, 0.27, 0.55)
const GRID_SQUARE_EDGE := Color(0.12, 0.16, 0.27, 0.8)
const GRID_LABEL := Color("#1f2a44")
## The line round the map, where it ends.
const MAP_EDGE := Color("#c8d0b8")

## Objectives by tier, and protected sites: fill and ink. Protected
## sites are violet, since blue and red mark the two sides in a world.
const SITES := {
	"primary": [Color("#c62828"), Color("#ffffff")],
	"secondary": [Color("#ef6c00"), Color("#ffffff")],
	"tertiary": [Color("#f9c74f"), Color("#3a2a00")],
	"protected": [Color("#7b3fa0"), Color("#ffffff")],
}
## A marker's radius in screen pixels, by tier.
const SITE_RADIUS := {"primary": 8.0, "secondary": 6.5, "tertiary": 5.0, "protected": 5.0}

## In a world, an objective's colour by who holds it, from the seat's
## side: its own side, the enemy, or nobody.
const HOLDERS := {
	"own": Color("#2a64c8"),
	"enemy": Color("#cf3326"),
	"": Color("#8a8a8a"),
}

## Units, as military map symbols are drawn: the seat's own in blue
## rectangles, the enemy in red diamonds, each framed in black.
const FRIEND_FILL := Color8(128, 224, 255)
const HOSTILE_FILL := Color8(255, 128, 128)
const SYMBOL_FRAME := Color("#111111")
## A unit's strength, as the small square on its symbol shows it.
const STRENGTH := {
	"fresh": Color("#2e9e44"),
	"pressured": Color("#e0c020"),
	"depleted": Color("#e07020"),
	"broken": Color("#c62828"),
}
## A selected unit's ring, and a unit in contact's.
const SELECTED := Color("#ffd400")
const IN_CONTACT := Color("#ff5a1f")
## The lines between the units in a contact and the enemy they fight.
const FIGHTING := Color("#c01530")
## Routes of moving units, and the ring of how far one's weapons reach.
const ROUTE := Color(0.08, 0.2, 0.45, 0.85)
const REACH := Color("#5a2a8a")
## The age of a report of the enemy, beside it.
const REPORT_AGE := Color("#8a1f1f")

## Names on the map: font size in pixels, colour, and how close in the
## map must be, in screen pixels to a kilometre, before the name shows.
const PLACES := {
	"town": [26, Color("#111111"), 0.0],
	"village": [15, Color("#222222"), 60.0],
	"town_part": [13, Color("#333333"), 250.0],
	"village_part": [12, Color("#555555"), 250.0],
	"colony": [12, Color("#555555"), 250.0],
	"settlement": [12, Color("#555555"), 250.0],
}
const WATER_LABEL := Color("#1d5fa3")
## A lake's least area for its name to show, in square metres, and the
## least closeness for the names of smaller ones.
const BIG_LAKE_M2 := 50000
const SMALL_LAKE_PX_PER_KM := 400.0

## The halo behind names, so they read over the map.
const HALO := Color(1, 1, 1, 0.85)
const HALO_PX := 4


## A road's look, for a kind the client does not know as a local road.
static func road(kind: String) -> Array:
	return ROADS.get(kind, ROADS["local"])


## A watercourse's look.
static func water(kind: String) -> Array:
	return WATER.get(kind, WATER["ditch"])


## A barrier's look.
static func barrier(kind: String) -> Array:
	return BARRIERS.get(kind, BARRIERS["wall"])


## A site's fill and ink.
static func site(tier: String) -> Array:
	return SITES.get(tier, SITES["tertiary"])


## A side as people name it: `NATO` or `Russia`.
static func side_name(side: String) -> String:
	match side:
		"nato":
			return "NATO"
		"russia":
			return "Russia"
	return side.capitalize()
