# Contributing to Project Olive Drab

Thank you for helping develop Project Olive Drab. This repository is a
documentation-first design project for a human-moderated, real-time,
roleplaying wargame.

## Use of AI tools

AI assistants are used for parts of this project's technical work —
repository setup, tooling, and any future software implementation. Game
design, rules content, and all written material are human-authored, not
AI-generated. This is separate from the Phase 4 AI rules-testing described
in the project roadmap, which uses AI to dry-run written rules for clarity
before human playtesting, not to write them.

## Before opening an issue or pull request

1. Read the [README](README.md) and the [project roadmap](docs/project/roadmap.md).
2. Search existing issues and pull requests so related discussion stays together.
3. Keep proposals small enough to test or review in one focused change.
4. Do not present an untested rule as settled. Mark assumptions and open questions
   clearly.

Use the issue forms for a rules question, playtest finding, documentation
inconsistency, or feature/design proposal. Use a pull request for a concrete
documentation or configuration change.

## Design and documentation changes

- Put governing prototype rules in `docs/reference/prototype/` and player
  orientation in `docs/learn/`; summaries do not replace their governing sources.
- Put GM preparation in `docs/gm/`, reusable forms in `docs/templates/`, and
  historical playtest evidence and optional rehearsals in `docs/history/`.
- Keep design decisions in `docs/decisions/` and project guidance in `docs/project/`.
- Update the relevant index or roadmap entry when adding a document.
- Keep project status and history in the [roadmap](docs/project/roadmap.md).
  The README only routes readers to their starting pages.
- Use descriptive filenames and relative Markdown links.
- Preserve the distinction between authoritative rules, provisional procedures,
  and observed playtest results.
- Keep real-world conflict references respectful and based on public sources.
  Do not add hateful, harassing, or celebratory depictions of violence.

## Playtest findings

Record the scenario, rules version, participants or roles, observed event, and
the effect on play. Separate observation from interpretation and proposed
changes. A finding can be useful even when it does not yet justify a rule
change.

## Pull requests

Pull requests should:

- Explain the design or documentation problem being addressed.
- Link related issues or playtest reports.
- Identify any changed assumptions, rules, links, or workflows.
- Keep unrelated cleanup out of the change.
- Include updated indexes or references when needed.

Before requesting review, run the repository's available validation commands and
`git diff --check`. Review rendered Markdown links and check that templates and
workflow YAML remain valid.

The Markdown-link check used by CI can also be run locally with Python 3:

```sh
python scripts/validate_markdown_links.py
```

It checks every repository Markdown file for relative links that escape the
repository or point to missing paths or heading fragments, including same-file
fragments and compatibility redirects. It ignores external links and uses only
Python's standard library. The workflow runs this same script on pull requests
to `main` and pushes to `main`.

## Licensing

By contributing, you agree to license your work as
[LICENSING.md](LICENSING.md#contributions) describes: code under the
AGPL-3.0-or-later and everything else under CC BY-SA 4.0, each with an
app-store permission. Map data from OpenStreetMap stays under the ODbL.

## Review expectations

Reviewers focus on clarity, testability, internal consistency, accessibility,
and whether a change preserves the intended human-moderated experience.
Discussion should be specific and constructive. Maintainers may ask for a
smaller experiment or a playtest before accepting a broad rules change.

## Security and private concerns

Do not report private or sensitive information in a public issue. See
[SECURITY.md](SECURITY.md) for reporting security concerns.
