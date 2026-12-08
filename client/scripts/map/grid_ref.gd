# SPDX-License-Identifier: AGPL-3.0-or-later
## Grid references, written from the map's frame, which the server and the
## map's files give: the map's south-west corner on the UTM grid, and the
## letters of each 100 km square it touches. Everything else about the
## grid, its zones and squares, is worked out on the server's side.
class_name GridRef
extends RefCounted

## The side of a 100 km square, in metres.
const SQUARE_M := 100000


## The grid reference of a place, in metres east and north of the map's
## south-west corner, to `digits` digits each way, 4 for a 10 m square,
## without the zone and band, as people give them inside one map: such as
## `FE 5374 9773`. Empty for a place in none of the frame's squares.
static func of(frame: Dictionary, x: float, y: float, digits := 4) -> String:
	var easting := floori(float(frame.get("west_m", 0)) + x + 1e-6)
	var northing := floori(float(frame.get("south_m", 0)) + y + 1e-6)
	var unit := int(pow(10.0, 5 - digits))
	for square: Dictionary in frame.get("squares", []):
		var e0 := int(square.e0)
		var n0 := int(square.n0)
		if easting < e0 or easting >= e0 + SQUARE_M or northing < n0 or northing >= n0 + SQUARE_M:
			continue
		@warning_ignore("integer_division")
		var east := (easting - e0) / unit
		@warning_ignore("integer_division")
		var north := (northing - n0) / unit
		return "%s %s %s" % [square.letters, str(east).pad_zeros(digits), str(north).pad_zeros(digits)]
	return ""
