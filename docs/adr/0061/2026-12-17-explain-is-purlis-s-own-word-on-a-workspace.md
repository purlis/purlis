# Amendment, 2026-12-17: "Explain" starts no persona's label on a workspace

purlis's tour of a repo (#616) reads "Explain this repo" on a workspace with one clone and "Explain
<repo>" on one with several. The check that no persona's action takes a built-in's label compares
whole labels, so "Explain web", on a workspace whose repo is `web`, passed and read as purlis's own.

`curation::parse` now refuses an action offered on a workspace whose label's first word is
"Explain", in any case. The file is left out of the menu with the usual warning naming it, and
`purlis persona lint` reports it. A repo's name is not compared: a workspace gains and loses clones,
and an action must not come and go with them. On a persona or the plane, where purlis has no such
row, the word is free (#9770).
