# A paired phone is told the computer's name, 2026-12-21

Amends [ADR 0136](../0136-a-phone-is-paired-once-by-a-code-and-reaches-its-home-only-by-its-own-key.md)
§5, for #10098.

- **A paired phone is told the computer's name in its snapshot** (client protocol 1.4,
  `home_name`), so it can say "Can't reach Studio Mac" and, with two computers, tell them apart.
- **It is the name the person gave the computer in its own settings**: macOS's computer name, or
  a Linux machine's pretty host name and else its host name. It is kept as a phone's own name is:
  one line, at most 64 characters, without what a reader would not see in it. It is read once, as
  the session host first sends a snapshot, so a rename shows from the host's next start.
- **It goes only over a paired phone's own link.** What the route is found by on a network stays
  random (§5): the computer's name is never advertised, and a phone before 1.4 is not sent it.
