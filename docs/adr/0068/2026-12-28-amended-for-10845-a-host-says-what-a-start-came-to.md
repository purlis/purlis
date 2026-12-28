# Amended for #10845, a host says what a start came to, 2026-12-28

Protocol 1.132 lets a window that lost the answer to a start ask what the start did. **Decided in
implementation** (D-10845-5 and D-10845-6). What the window makes of it is
[ADR 0089's amendment](../0089/2026-12-28-amended-for-10845-a-lost-start-is-asked-of-before-it-marks-for-good.md).

1. **`start_came_to` names a start by its project and run**, and the host answers `starting`, `ran`
   with the sandbox it applied, `nothing`, or `not_known`. A chat's program id would not do: a chat
   started again keeps it. **Once the host says `nothing`, that run never starts there**: a start
   with it that arrives later is refused with `not_started`. So the answer stays true. *D-10845-5.*
2. **`which_host` answers a name the host makes up each time it starts**, 32 random bytes that it
   holds in memory alone, and the window asks it before it sends a start. Every answer to
   `start_came_to` carries the same name, so the window knows whether the host that answers is the
   one it asked; the question does not say which name is expected. A host never saw a start its
   predecessor took, so it is the window that decides whose `nothing` counts. The host keeps the
   last 4,096 starts, and once it has let one go it answers `not_known` of any it does not have.
   *D-10845-6, amended 2026-12-29.*

Both are allowed wherever `programs_of` is. A host before 1.132 answers `unknown_command`,
and nothing can then be shown of a start lost there.
