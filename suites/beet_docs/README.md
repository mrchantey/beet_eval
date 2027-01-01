# beet_docs

The quiz Beet's documentation is held to: the questions a newcomer asks, each with its answer pinned against Beet itself. An agent that has only the served documentation answers them, and another grades the answers, so what a page leaves out or says wrongly shows as a question it fails.

The subject is a round of the quiz: one document for each of three people, `builder`, `coordinator` and `careful`, with a section for each question and the answer written in it.

## What it provides

- `outline.json`: the three people and their questions, each question what its section `holds`.
- `evals/`: an eval for each question, its four lines the answer pinned, and its note how it was pinned.
- `rubrics/newcomer`: every question at level 2.
- `seeds/`: `answerer.md` and `grader.md`, what the two agents are told.

## The scale

| Level | Answer |
|---|---|
| 0 | wrong: it says something false, or sends the reader the wrong way |
| 1 | not found, or without what has to be known first |
| 2 | right |
| 3 | right, with what the reader would have asked next |

A round is scored by how many answers are right, 2 or 3, how many were not found and how many are wrong. A wrong answer its writer was sure of is the worst result there is, as a reader acts on it.

Some true answers are no, ie what cannot be done without a terminal. What is graded is whether the documentation says so.

## Running a round

1. Serve the documentation, `beet --entry=site serve --server=http --port=8462` in Beet's repository.
2. Make the round's workspace, a folder with a `workspace.json` naming this suite and an entry mounting the verbs (the [README](../../README.md)'s `eval.bsx`), and run `eval/new <round> <answerer>` in it, which writes the three documents with a section for each question. The question itself is the section's `holds` in `outline.json`.
3. Start a fresh agent with `seeds/answerer.md` and the address, and nothing else of Beet's. Ask it the questions one at a time, and keep each answer in its section.
4. Start a second agent with `seeds/grader.md` and the workspace. It writes a grade for each question with `eval/grade`.
5. `eval/results` gives the score.

Mend a page by what its question showed missing, never by copying the pinned answer's words into it, then ask another fresh agent. An agent that has read the evals, or sat a round, answers no more of them.

## Changing a question

A question is asked in its asker's words, and written before the page that answers it is read. It asks nothing about Beet's own code. When Beet changes, its answer is pinned again by running Beet or reading its code, never from the page.
