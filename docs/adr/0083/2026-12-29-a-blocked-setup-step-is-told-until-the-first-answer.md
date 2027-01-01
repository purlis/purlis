# Amendment, 2026-12-29: a blocked setup step is told only until the first answer (#10710)

Status: **proposed**, for the operator to accept by merging #10948. It narrows one row of
[the list of 2026-12-27](2026-12-27-usage-data-goes-to-posthog-eu-after-a-yes.md) and adds no event
and no field.

*Setup blocked* is told once per device for each step. **It is told only until that device's first
chat is answered, or is noted as passed.** The event answers one question: where do new people stop
before a first working chat? The same refusals happen to someone who has used purlis for months, a
mistyped clone among them, and would make them look new.

- A step is told with the first reason it had. A later reason for the same step is not told.
- The person's own Cancel is no blocked step, and neither is purlis asking for an approval.
- **The cost** is the one the 2026-12-27 amendment already takes for the first answer. Once a device
  is more than a day old, purlis notes at its next start that a first answer may have happened. So
  someone who is still stuck when they open purlis on a later day is told by what blocked them
  before that, and by nothing after it. (Replaced by [2026-12-31](2026-12-31-a-milestone-is-told-whenever-it-first-happens.md).)
