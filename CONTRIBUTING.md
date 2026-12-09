# Contributing to Project Olive Drab

Thank you for helping develop Project Olive Drab, a free, open-source,
real-time roleplaying wargame being built as a video game. The game's code
is Rust, in `crates/`; its desktop client is a Godot project, in
`client/`; its maps, rule numbers and scenarios are in `data/`; and its
documentation is Markdown, in `docs/`.

## Use of AI tools

Much of this project is written with Anthropic's Claude, an AI
assistant, under the project owner's direction. That includes most of the
code and much of the documentation. OpenAI's Codex reviews pull requests,
and wrote some of the code. The owner makes
the game's design and rule decisions and decides what is merged. Where a
rule still leaves a call open, the engine uses a clearly marked placeholder
formula until the owner decides it; the
[game code guide](crates/README.md#placeholder-formulas) lists them.

## Before opening an issue or pull request

1. Read the [README](README.md) and the [project roadmap](docs/project/roadmap.md).
2. Search existing issues and pull requests so related discussion stays together.
3. Keep proposals small enough to test or review in one focused change.
4. Do not present an untested rule as settled. Mark assumptions and open questions
   clearly.

Use the issue forms for a rules question, playtest finding, documentation
inconsistency, or feature/design proposal. Use a pull request for a concrete
change to the code, data, documentation or configuration.

## Where things go

- Game code goes in `crates/`. The [game code guide](crates/README.md)
  explains each crate and how to run it. All game logic stays in Rust.
- The Godot desktop client goes in `client/`. It only shows the game and
  sends orders; its [guide](client/README.md) has the rules for its code.
- Maps go in `data/map/`, rule numbers in `data/rules/`, and scenarios in
  `data/scenarios/`.
- The rules the engine plays are in `docs/reference/prototype/`; summaries
  do not replace them.
- Keep design decisions in `docs/decisions/` and project guidance in
  `docs/project/`.
- `docs/archive/` keeps the pages of the dropped tabletop game. Don't add to
  it.
- Update the relevant index or roadmap entry when adding a document.
- Keep project status and history in the [roadmap](docs/project/roadmap.md).
  The README stays a short introduction.
- Use descriptive filenames and relative Markdown links.
- Keep the rules, the engine's placeholder formulas and numbers, and
  observed results apart: a placeholder is not a decided rule.
- Keep real-world conflict references respectful and based on public sources.
  Do not add hateful, harassing, or celebratory depictions of violence.

## Findings

For a strange result from the engine, give the scenario file and the seed:
the same pair always plays the same day, roll for roll. For a playtest,
record the scenario, rules version, participants or roles, observed event,
and the effect on play. Separate observation from interpretation and
proposed changes. A finding can be useful even when it does not yet justify
a rule change.

## Pull requests

Pull requests should:

- Explain the problem being addressed.
- Link related issues or playtest reports.
- Identify any changed assumptions, rules, links, or workflows.
- Keep unrelated cleanup out of the change.
- Include updated indexes or references when needed.

Before requesting review, run the checks CI runs, and `git diff --check`:

```sh
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Review rendered Markdown links and check that templates and workflow YAML
remain valid.

To run the Markdown-link check locally, use the following command.

```sh
cargo test --locked --test markdown_links
```

It checks every repository Markdown file for relative links that escape the
repository or point to missing paths or heading fragments, including same-file
fragments and compatibility redirects. It ignores external links. `cargo test`
runs it too, and so does CI, on pull requests to `main` and pushes to `main`.

## Licensing

By contributing, you agree to license your work as
[LICENSING.md](LICENSING.md#contributions) describes: code under the
AGPL-3.0-or-later and everything else under CC BY-SA 4.0, each with an
app-store permission. Map data from OpenStreetMap stays under the ODbL.

## Review expectations

Reviewers focus on clarity, testability, internal consistency, accessibility,
and whether a change preserves the experience the
[game concept](docs/project/game-concept.md) describes.
Discussion should be specific and constructive. Maintainers may ask for a
smaller experiment or a playtest before accepting a broad rules change.

## Security and private concerns

Do not report private or sensitive information in a public issue. See
[SECURITY.md](SECURITY.md) for reporting security concerns.
