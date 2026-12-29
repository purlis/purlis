# Amended 2026-12-29: what withdraws a lost start's mark

**Ruled by the steward on 2026-12-29**, on the review of #10870 (#10845). It amends
[the amendment of 2026-12-28](2026-12-28-amended-for-10845-a-lost-start-is-asked-of-before-it-marks-for-good.md),
and through it item 2 of
[the amendment for D-2050-27](2026-10-28-a-docker-pools-runner-lets-the-browser-engine-make-its-sandbox.md).

1. **A lost start that was sent without the sandbox is a mark at once.** Nothing is asked of it.
2. **Only the host that was asked before the start withdraws its mark.** The window asks the
   runner's host for its name just before it sends the start
   ([ADR 0068's amendment](../0068/2026-12-28-amended-for-10845-a-host-says-what-a-start-came-to.md)),
   and keeps the name's SHA-256 with the lost start. The host makes the name up as it starts and
   holds it in memory alone. A host that was started again or replaced since answers under another
   name, and that confirms the mark, whatever it says. So does a host that gives no name, one before
   protocol 1.135 among them: there a start whose answer is lost is a mark at once. A start still waiting past the
   pool's answer wait on such a host is left to its late answer, as a cancelled one is.
3. **A mark is withdrawn within ten minutes of the start, or not at all**
   (`runnertaint::WITHDRAWN_WITHIN`). Past them it is a mark like any other, whether or not anything
   could be asked meanwhile. So a project whose folder was moved or deleted, or a window that stays
   closed, leaves no runner being checked for ever.
4. **A lost start marks the runner it was sent to**, and no other runner of its pool. Where that
   runner is gone, nothing is marked; a machine without Docker is never gone. Where the link did not
   say which runner it reached, every runner the pool keeps is marked, as before. So is every
   runner of the pool where a chat that is running says it runs without the sandbox.
5. **A start is sent only once the host has said which one it is.** The wait for that is the
   start's own: Cancel ends it, and the pool's answer wait ends one that nobody can cancel. A start
   given up on there was never sent, so it marks nothing. One cancelled after it was sent is left to
   its late answer, as before.

*Residual risk:* within those ten minutes, the check relies on the word of the runner's host.
