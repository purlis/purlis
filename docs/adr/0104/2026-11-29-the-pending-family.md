# Amendment, 2026-11-29 (#8115, R-448, map #7990): the pending family

**What purlis is still reading is one family, `ui/pending`**: a sentence ("Reading the project…",
"Finding files…") with a turning mark before it. Its parts are `root`, `mark` and `words`. The
Changes view and the Explorer each kept a private copy, `Pending`, and both now import the
family's.

**Why.** The Repos view will say the same thing (design UI.9, review3 G12), and a third copy is
what the families exist to prevent. The two copies already differed by one class: the Explorer's
words wore the secondary role, and the Changes view's took the muted colour its bar gives every
sentence. `secondary` keeps that difference, so neither view's look moves.

**Where it stands still lays it out.** The root keeps the window's `pending` class, so the
Explorer's line, the Changes view's bar and a dialog draw it as before. A theme reaches its root's
words' colour alone (`pending.root.text`, the next release's manifest version). The mark takes the
words' colour, and reduced motion stops its spin through the motion tokens.
