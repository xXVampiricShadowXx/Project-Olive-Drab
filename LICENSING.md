# Licensing

Project Olive Drab is free and open source, under two licenses, plus a
third for map data taken from OpenStreetMap:

- **Code** is under the GNU Affero General Public License, version 3 or
  any later version (AGPL-3.0-or-later), with the
  [app-store permission](#for-the-code) below. The full text is in
  [LICENSE-CODE.txt](LICENSE-CODE.txt). Code means the game's code (the
  Rust crates in `crates/` today, and any game code added later),
  `scripts/`, `tests/` and `.github/workflows/`.
- **Everything else**, meaning the docs, rules, art, maps and game data,
  except the map data below, is under the Creative Commons
  Attribution-ShareAlike 4.0 International license (CC BY-SA 4.0), with
  the [app-store permission](#for-everything-else) below. The full text is
  in [LICENSE.md](LICENSE.md).
- **Map data from OpenStreetMap** is under the Open Database License 1.0
  (ODbL), because [OpenStreetMap](https://www.openstreetmap.org/copyright)'s
  data is. It means OpenStreetMap data and the terrain maps the map
  builder in `crates/mapgen` builds from it: every file in a map's folder
  under `data/map/`, such as `data/map/sejny/`, except its `settings.toml`
  and its picture. A map's `terrain.toml`, `sites.toml` and `report.md`
  credit OpenStreetMap and name the ODbL at their top. Pictures drawn from
  that data, such as the builder's `preview.svg`, are art under CC BY-SA
  4.0, and they keep the OpenStreetMap credit. The full text of the ODbL
  is at <https://opendatacommons.org/licenses/odbl/1-0/>.

  These maps also hold data from GUGiK, Poland's mapping agency: its
  topographic database and height models, which are free of charge and
  free to use for any purpose. Each map credits GUGiK beside
  OpenStreetMap.

All three licenses let anyone use, change and share the work, as long as
they keep its credits and anything they pass on stays under the same
license. The AGPL adds one rule for servers: anyone who runs a changed
version of the code for other people over a network must offer those
people its source code.

Where this summary and a license text differ, the license text wins.

## App-store permissions

App stores add terms and DRM that can conflict with these licenses. The
permissions below let the game ship through them, as long as the same work
also stays openly available elsewhere.

### For the code

As an additional permission under section 7 of the GNU Affero General
Public License, you may convey this program, or a work based on it,
through an app store or game store, such as Apple's App Store, Google Play
or Steam, even if the store's terms and conditions, or the technical
measures it applies (such as DRM or device limits), are incompatible with
the AGPL. You may do so only if the complete source code (the AGPL's
"Corresponding Source") is also available under the AGPL, with or without
this permission, through a channel without those terms and measures, such
as a public code repository. All other terms of the AGPL still apply.

### For everything else

As a permission separate from and in addition to CC BY-SA 4.0, the
licensors of this repository's CC BY-SA 4.0 material let you share that
material, or adapted material based on it, through an app store or game
store, such as Apple's App Store, Google Play or Steam, even if the
store's terms and conditions, or the technical measures it applies (such
as DRM or device limits), would otherwise break Section 2(a)(5)(C) or
Section 3(b)(3) of CC BY-SA 4.0. You may do so only if the material you
share is also available under CC BY-SA 4.0, with or without this
permission, through a channel without those terms and measures, such as a
public repository. All other terms of CC BY-SA 4.0 still apply.

### For map data from OpenStreetMap

The project can't add a permission to the ODbL, because OpenStreetMap's
contributors hold the rights to that data. The ODbL doesn't need one:
its section 4.7(b) already lets you share the data under a store's terms
or DRM, as long as you also give the same people a copy without them,
free and just as easy to get, such as this public repository.

## Contributions

By contributing to this repository, you agree to license the code you
contribute under the AGPL-3.0-or-later, and everything else you contribute
under CC BY-SA 4.0, each with its app-store permission above. Changes to
map data from OpenStreetMap stay under the ODbL.
