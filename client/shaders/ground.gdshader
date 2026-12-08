// SPDX-License-Identifier: AGPL-3.0-or-later
// The ground: the map's cover, shaded by its relief as the map builder's
// preview shades it. Flat ground keeps its colour; slopes facing the light,
// from the north-west, are lighter, and slopes facing away darker.
shader_type canvas_item;

// The relief: the ground lit from the north-west, from 0 to 1.
uniform sampler2D relief : filter_linear_mipmap;
// The relief's value on flat ground.
uniform float flat_level = 0.70588;
// How much the relief shows, from none to all.
uniform float strength : hint_range(0.0, 1.0) = 1.0;

void fragment() {
	vec4 cover = texture(TEXTURE, UV);
	float shade = clamp(texture(relief, UV).r / flat_level, 0.4, 1.4);
	float light = mix(1.0, 0.35 + 0.65 * shade, strength);
	COLOR = vec4(cover.rgb * light, cover.a);
}
