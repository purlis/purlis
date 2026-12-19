# "Explain this repo" is purlis's fifth curation action

**Amends [ADR 0061](../0061-a-curation-action-is-a-chat-with-its-prompt-typed-and-never-sent.md), 2026-12-16**, ticket #616.

## What

`charter/explain-repo` opens a chat that gives a short tour of a repo, by the built-in skill
`purlis-explain-repo`. It differs from the other four in three ways:

- It is offered only on a workspace that holds a clone, and a workspace with several clones has a
  row for each (`charter/explain-repo:<repo>`, "Explain <repo>"), so the chat does not open with a
  question.
- It comes after every persona's actions, so no row that was there moves.
- Its row says, under its label, what the chat is asked: "A tour in the chat. It is asked to
  change nothing, and asks you before it saves what it learned."

The First task tab points at it for the repo the task ran in, never as its primary button.

## What it does not promise

The chat runs at the project's sandbox level and can write its workspace. purlis does not make
it read-only, so no words in the window say it changes nothing. It holds no pass: a write it
makes to memory or `workspace.md` goes the way any chat's does.

## The descriptions

The built-ins' descriptions stay within 5,000 characters (ADR 0102, amended 2026-11-13): six
others lose words that said a thing twice, and every `Not for` neighbour stays.
