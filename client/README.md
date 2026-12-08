# The desktop client

The desktop client is how people will play Olive Drab: a
[Godot](https://godotengine.org) project, written in GDScript. It only
shows the game and takes orders. Every rule, and the world itself, lives in
the Rust crates and the world server, which the
[game code guide](../crates/README.md) explains. Keeping the client thin
means another one could replace it without touching the game.

For now it draws the Sejny map, to look around. Joining a world, seeing
your units and enemy reports, and giving orders come next, in milestone 3
of the [roadmap](../docs/project/roadmap.md).

![The client showing the whole 10 km Sejny map: the town in the middle, objectives as red, orange and yellow circles, protected sites as blue squares, roads, rivers, lakes, woods and the 1 km grid](../docs/images/client-map-whole.jpg)

## Run it

You need [Rust](https://rustup.rs) and **Godot 4.7.2**, the standard
build rather than the .NET one:
[download it](https://godotengine.org/download/archive/4.7.2-stable/).
The client is built and checked with 4.7.2.

1. From the repository's top folder, write the map for the client:

   ```sh
   cargo run -p olive-drab -- client-map
   ```

   It reads the Sejny map in `data/map/sejny/` and writes `cover.png`,
   `relief.png` and `map.json` to `client/map/sejny/`. Git ignores that
   folder, so run the command again after the map or the export changes.
   Without it, the client says it has no map.
2. Start Godot, choose **Import**, and pick `client/project.godot`.
3. Press **F5**, or the play button at the top right, to run it.

## Controls

| To | Do this |
|---|---|
| Pan | Drag with any mouse button, or use the arrow keys |
| Zoom | Turn the mouse wheel, or pinch a touchpad: the point under the pointer stays put. `+` and `-` zoom on the middle of the screen. |
| See the whole map again | Press `Home` |
| See what a marker is | Point at it |

The bottom left shows a scale bar and the grid reference under the
pointer, to 10 m, such as `FE 5374 9773`.

![The client zoomed in on the centre of Sejny, at about a metre a pixel: streets, buildings, the river Marycha, objectives, and the name, kind and grid reference of the county office under the pointer](../docs/images/client-map-town.jpg)

## How the map looks

- The ground is the map's land cover, a colour for each kind, shaded by
  its relief as if lit from the north-west. Lakes, woods and built-up
  ground are part of it.
- Roads are wider the bigger they are. Tracks, cycleways and footpaths
  are thin, and some are dashed. Bridges are dark under the road; fords
  are rings.
- Objectives are circles: red for primary, orange for secondary and
  yellow for tertiary. Protected sites, such as churches and schools, are
  blue squares.
- Hedges, walls and other barriers, and the outlines of buildings, show
  only close up. Ditches show from part way in.

The colours follow the map builder's preview, `data/map/sejny/preview.svg`.

## What's in here

```text
project.godot              the Godot project
main.tscn                  the main screen
icon.svg                   the client's icon
scripts/
  main.gd                  the main screen: reads the map and sets up the view
  map/
    map_data.gd            reads the files client-map writes
    map_view.gd            the map's layers: the ground, buildings and lines
    map_layer.gd           one layer of lines, drawn again only when the scale changes a lot
    map_style.gd           colours and widths
    map_camera.gd          panning and zooming
    map_overlay.gd         names, markers, grid labels, the scale bar, the credit, and what a marker is
    grid_ref.gd            grid references, from the map's frame
shaders/
  ground.gdshader          the land cover shaded by the relief
tests/
  run_tests.gd             the checks
  strict.gd                makes GDScript's warnings errors, for the checks
map/                       the maps client-map writes, which Git ignores
```

The `.uid` files beside the scripts are Godot's: it uses them to find a
script after it moves. Keep each with its script.

## Check it

CI runs these checks on every pull request. To run them yourself, export
the map as above, then, from the repository's top folder, where `godot` is
the Godot 4.7.2 program:

```sh
godot --headless --path client --import
godot --headless --path client --script res://tests/strict.gd
godot --headless --path client --script res://tests/run_tests.gd
```

The first imports the project. The second writes `client/override.cfg`,
which makes each warning Godot shows by default an error, so that a
warning fails the checks; Git ignores that file, and you can delete it
afterwards. The third reads the map, checks what the client works out from
it against what the Rust side wrote, such as each objective's grid
reference, then runs the main screen for a moment, zooms and pans it. It
fails if a check fails or anything logs an error or a warning.

## Rules for the client's code

- GDScript only: no C#, no GDExtension and no plugins.
- No game logic. The client draws what the world server and the map's
  files give it, and sends orders. Where it would need a rule, the answer
  belongs in Rust.
- Give every variable, argument and return a type where GDScript can
  check it, and leave no warnings.
- Places come from the server and the map's files as metres east and
  north of the map's south-west corner. The client draws in metres too,
  with north up: `MapData.to_world` and `to_map` turn one into the other.
- Start every script with `# SPDX-License-Identifier: AGPL-3.0-or-later`,
  and every shader with the same line after `//`. The client's code is
  under the AGPL like the rest of the game's code; see
  [LICENSING.md](../LICENSING.md).
