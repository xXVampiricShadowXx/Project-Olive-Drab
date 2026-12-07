# Project Olive Drab

Project Olive Drab is a free, open-source **real-time roleplaying wargame**
set in a present-day World War III. The countries, places and map data are
real; only the characters are made up. It is being built as a video game: a
persistent world that keeps running in real time, where friends command
units on opposite sides. The first world is Sejny, a Polish town in the
Suwałki Gap.

**You can't play it yet.** The rules engine already plays a whole scripted
day on a real 10 km map of Sejny. Next comes a playable prototype with a
desktop client. The [roadmap](docs/project/roadmap.md#current-status) has
the current status and the milestones.

![The engine's replay of a day in Sejny: NATO and Russian units on the map, their routes, and a count of who holds the town's objectives](docs/images/sejny-day-replay.jpg)

_The Sejny day at 12:34, in the engine's replay. Map data ©
[OpenStreetMap contributors](https://www.openstreetmap.org/copyright)
(ODbL) and GUGiK._

## Watch the engine play a day

You need [Git](https://git-scm.com) and [Rust](https://rustup.rs). Then run:

```sh
git clone https://github.com/xXVampiricShadowXx/Project-Olive-Drab.git
cd Project-Olive-Drab
cargo run --release -p olive-drab -- run data/scenarios/sejny-day.toml --replay sejny-day.html
```

The first build takes a minute or two. Then open `sejny-day.html` in any
browser and press play. The [game code guide](crates/README.md) explains
what you see, and the engine's other commands.

## Help build it

- [CONTRIBUTING.md](CONTRIBUTING.md): how to propose a change, and the
  checks to run first.
- [Game code guide](crates/README.md): the Rust rules engine, map builder
  and replay viewer, and how to run them. All game logic lives there; the
  planned Godot desktop client will only show the game and send orders.
- [Roadmap](docs/project/roadmap.md): what's done, the milestones ahead,
  and the history.
- [Game concept](docs/project/game-concept.md): the long-term vision and
  the design principles.
- [Documentation catalog](docs/index.md): pages by purpose.

Use the issue forms for rules questions, playtest findings, documentation
inconsistencies, and design proposals. Keep player-identifying details out
of public reports.

Development tooling for this repository uses AI assistance for technical
work such as repository setup and code; see
[CONTRIBUTING.md](CONTRIBUTING.md#use-of-ai-tools) for what that does and
does not cover.

## The tabletop game (on hold)

Olive Drab began as a tabletop game run by a game master, and its rules are
the ones the engine plays. Its first test, one infantry company a side in
Brackenford, a fictional town, is on hold while the video game is built.
Its packet stays ready:

- **Players:** [Learn to play](docs/learn/index.md), three short pages, then
  the [quick reference](docs/reference/quick-reference.md) during play.
- **Game masters:** [GM preparation](docs/gm/index.md).
- **Rules:** the [prototype rules](docs/reference/prototype/index.md). If
  another page disagrees with them, the rules win.

---

[Code of conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md) ·
[Licenses](LICENSING.md)
