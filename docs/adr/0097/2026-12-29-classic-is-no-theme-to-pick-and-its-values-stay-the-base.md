# Amendment, 2026-12-29 (#10898): Purlis Classic is no theme to pick, and its values stay the base

**Proposed.** The maintainer ruled on 2026-12-29 (#10887) that Purlis Classic is retired and that
custom themes keep working. This says how. Nothing here is built yet.

§1 says core gives every token its default value, "which is Purlis Classic's". So Classic does
three jobs: it is a theme a person picks, a parent a theme `extends`, and the value of every token
a theme does not name. **Only the first job ends.**

- **The base values are core's own.** They are what Purlis Classic's `theme.json`, core's geometry
  and core's font stacks hold today, in a dark and a light. They are no theme: no card, no line in
  `purlis theme list`, no picture of every story. The consent floors (§6) go on drawing the base's
  values in place of a colour that breaks one.
- **A base value never changes.** A token added later gets a base value in dark and in light, and
  in both densities where it is geometry: the value of the token that drew its part before, as new
  tokens have had until now. The pull request that adds the token adds it.
- **`extends: "purlis-classic"` stays valid for as long as format 2 is read**, and means the base
  values with the component parts Classic names. `purlis-dark` and `purlis-light` go on meaning
  the same there. A theme that extends nothing, a format 1 file, an extension's theme and an import
  start from the base values as they do today. No theme is refused, moved to Purlis or rewritten.
- **As a pick, `purlis-classic` is an old id that draws Purlis**, by the tag it was picked with:
  its light draws Purlis's light, its dark or no appearance Purlis's dark, and `system` follows the
  system. It is drawn by the tag and not by the appearance's id, so more contrast draws Purlis's
  high-contrast appearance. No file is rewritten. The id stays reserved: no theme folder takes it.
- **The manifest and the vocabulary lose nothing** (ADR 0103 §1, and format 2 only grows). No part,
  layout word or geometry token is Classic's alone: any theme may set a strip of tabs, a square
  corner or a gutter of 0, and the window goes on drawing them.
- **What a theme does not name follows the window.** A property no part sets is the family default
  (ADR 0103 §5). When purlis redraws a family, a custom theme's buttons and rows are redrawn too, in
  that theme's own colours, sizes and named parts. "Custom themes keep working" means that every
  value a theme names is still honoured and the theme is still drawn. It does not mean that no pixel
  moves. A change to a family default is therefore checked over the base values too: no theme that
  fitted may stop fitting, and the floors hold.

## What was rejected

- **Falling back to Purlis.** A theme that names ten colours was chosen against Classic's other
  colours. Over Purlis's it would mix two palettes, and "Duplicate as my theme" on Classic wrote
  themes that name nothing but their parent, which would turn into Purlis whole.
- **Refusing a theme that extends Classic.** It breaks the promise that a theme valid in one release
  is valid in every later one of its format, and it breaks shared themes for a whole team at once.
- **Writing Classic out as a folder for each person who picked it.** It rewrites files nobody asked
  to have changed, and keeps as many Classics as there were picks.
- **Holding today's family defaults for custom themes.** It keeps two looks of every family for
  good, which is what retiring Classic is meant to end.

## Consequences

- The window keeps the code that draws a strip of tabs, flush regions and an accent separator. What
  is retired is a choice and its pictures, not that code.
- `purlis-classic` means Purlis as a pick and the base values as a parent. `purlis-dark` has had the
  same two meanings since #3034.
- The stories keep one small cell over the base values, for the families whose parts Classic names,
  so the shapes only a custom theme draws are still seen.
