# Project Olive Drab

Project Olive Drab is a free, open-source **real-time roleplaying wargame**
set in a present-day World War III. The countries, places and map data are
real; only the characters are made up. It is being built as a video game: a
persistent world that keeps running in real time, where friends command
units on opposite sides. The first world is Sejny, a Polish town in the
Suwałki Gap.

**It's an early prototype.** The rules engine plays a whole day on a real
10 km map of Sejny, and in the desktop client you can command either side
of that day, against the other side's script:
[Play a Sejny day](docs/play.md) says how. The
[roadmap](docs/project/roadmap.md#current-status) has the current status
and the milestones.

**[Download the public playtest](https://github.com/xXVampiricShadowXx/Project-Olive-Drab/releases)** for Windows, macOS or Linux.
No account is needed. Press **F8** to mark a moment, then open
**[Feedback](docs/play.md#send-playtest-feedback)** to report it privately.
If you can't reach the map, [report a launch problem or crash](https://olive-drab-playtest.steelyquail256.chatgpt.site/).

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
- [Game code guide](crates/README.md): the Rust rules engine, world
  server, map builder and replay viewer, and how to run them. All game
  logic lives there.
- [Desktop client](client/README.md): the Godot client people play with.
  It only shows the game and sends orders.
- [Game concept](docs/project/game-concept.md): what the game is meant to
  be, and its design principles.
- [Roadmap](docs/project/roadmap.md): what's done, the milestones ahead,
  and the history.
- [Documentation catalog](docs/index.md): the rules the engine plays,
  recorded decisions, and the rest of the docs.

Use the public issue forms for rules questions, findings you want to
discuss openly, documentation inconsistencies and design proposals.
Keep player-identifying details out of reports.

Much of this project, code and documentation alike, is written with AI
assistants under the owner's direction; see
[CONTRIBUTING.md](CONTRIBUTING.md#use-of-ai-tools).

Olive Drab began as a tabletop game run by a game master. That game was
dropped in December 2026, and its pages are kept in the
[archive](docs/archive/tabletop/index.md).

---

[Code of conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md) ·
[Licenses](LICENSING.md)
