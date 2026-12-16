---
name: purlis-explain-repo
description: When a person asks to explain or tour a repo in a purlis workspace. Not for changing it (purlis-repo-work).
---

# Explain a repo

Give the person who is new to a repo a short tour of it, in this chat. **Change nothing**:
write no file, install nothing, run no build and no test, and commit nothing.

## 1. Read

In the repo's folder in this workspace, read what says how it is meant to be understood: its
README, its `CLAUDE.md` or `AGENTS.md`, its top folders, its manifest files and its CI
workflows. `git log --oneline -20` shows what is moving. If the prompt names no repo and the
workspace holds more than one, ask which.

## 2. Tell

In the chat, in about a screen:

- what it is and who it is for;
- the folders that matter, one line each;
- how it is built, tested and run, with the commands the repo itself names;
- where to start reading for a first change;
- anything that surprised you, and anything you did not find.

Say what you read and what you inferred. Then offer to go deeper into one part.

## 3. Ask before saving

Ask the person whether to save what you learned, and say what you would write and where. Save
only after they say yes, by the `purlis-remember` skill, which says where a fact goes. If they
say no, or nothing, save nothing.
