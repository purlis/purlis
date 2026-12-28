# Amended for #10845, a host says what a start came to, 2026-12-28

Protocol 1.134 lets a window that lost the answer to a start ask what the start did. **Decided in
implementation** (D-10845-5 and D-10845-6). What the window makes of it is
[ADR 0089's amendment](../0089/2026-12-28-amended-for-10845-a-lost-start-is-asked-of-before-it-marks-for-good.md).

1. **`start_came_to` names a start by its project and run**, and the host answers `starting`, `ran`
   with the sandbox it applied, `nothing`, or `not_known`. A chat's program id would not do: a chat
   started again keeps it. **Once the host says `nothing`, that run never starts there**: a start
   with it that arrives later is refused with `not_started`. So the answer stays true. *D-10845-5.*
2. **`which_host` answers a name the host makes up each time it starts**, and the window asks it
   before it sends a start. A host says `nothing` of a run it never saw only where it is told its
   own name: one started again since would have no record of a start its predecessor took. It keeps
   the last 4,096 starts, and once it has let one go it answers `not_known` of any it does not have.
   *D-10845-6.*

Both are allowed wherever `programs_of` is. A host before 1.134 answers `unknown_command`, and the
window goes by `programs_of`.
