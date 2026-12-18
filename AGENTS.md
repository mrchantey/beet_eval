# beet_eval

beet_eval evaluates a subject against suites of evals and rubrics: mechanical checks, grades with verbatim evidence, results every rubric reads, and the next unit of work. Markdown documents are the first subject and Office forms the renderer, with agents writing, grading and building through its routes. `README.md` fixes the words and the module docs carry the law; the library holds the data model.

## Context

This repository builds on Beet, which sits beside it at `../beet`. Before working here, read `../beet/AGENTS.md` whole and the descriptions of Beet's skills, `../beet/.agents/skills/*/SKILL.md`, and follow them, and every skill that applies, as if working in Beet, as Beet's own instructions build on the global ones. This file holds only what differs here, and wins where the two conflict.

What differs from Beet's conventions:

- Depend on the `beet` facade, never the individual crates: external `#[action]`/`#[template]` macro expansions emit `beet::` paths, which only resolve against the facade. Direct bevy paths go through `beet::exports::bevy`.
- Tests use `#[beet::test]` and `beet::test_main!()`, the facade re-exports of the beet_core harness; the `test_main!` invocation is `#[cfg(test)]` gated so a plain build does not need the facade's `testing` feature.
- Behavior beet should own goes upstream in `../beet`, left unstaged there for review, each change kept to the files it needs.
- No course material or real business data is committed: tests run on synthetic fixtures under `tests/fixtures/`, and comparisons against a live workspace run from uncommitted captures under `.agents/tmp/`.
- `.agents/` is gitignored here, skills excepted.
- The loop runs as routes, not as skills: a workspace's `iterate.bsx` asks `eval/next` for each unit and requests it of the clerk's, grader's or builder's route, each building a thread for its unit (`src/iterate/mod.rs`, and the fixture's `tests/fixtures/acme/iterate.bsx` with its role threads under `templates/`), each role's procedure the seed `seeds/<role>.md` of the document suite, its tools the verbs as beet `<RouteTool>`s at the paths a person runs them. A coach's sitting is a person's, so the loop stops at it: the sitting is a held thread entered by its url, `coach.bsx`'s `coach/<claim id>`, its behavior `templates/CoachSitting.bsx` (`src/coach/mod.rs`).
- `.agents/skills/` holds the skills an agent runs beside the loop, `write-criteria`, `write-rubric` and `ingest-source`, written for any workspace and cited by path from each workspace's `AGENTS.md`; a workspace's own specifics live in its own copy, layered over these. They are committed, so they name no course and no business.

## Commands

- `just cli <args>`: this package's beet binary `beet-eval`, the stock runner plus `EvalPlugin`, serving `main.bsx`
- `just test`: the native suite
- `just fmt`: the pinned nightly format, never `cargo fmt`
