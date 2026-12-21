# Amended 2026-12-21: a persona's Allow is kept one tool line at a time

*For #9965, spec #10133. Amends section 1's persona grants as #1362 (D-1362-7, D-1362-13) and
the operator's ruling of 2026-10-12 (D-PE-ruling-1) left them, and the amendment of 2026-12-19
on several named tools for one program. The person's ruling of 2026-12-21: an Allow per tool
line.*

## What changes

A persona's Allow on a machine was one decision over all its hosts and all its tools, kept as
one digest. Pressing Allow armed every line, and editing any one line voided all of them.

Now each tool line has a state of its own on the machine: **allowed**, **waiting** or
**refused**. The persona's hosts keep their one Allow, bound to the hosts as before.

- **A state is bound to its line whole**: SHA-256 over the line as `Tool::whole` spells it (its
  name, program, vault, keys and how each is handed) and whether the persona is the project's
  default (`persona::line_digest`). A change to one line voids that line alone. A new line
  comes in waiting. A line taken out of the file loses its state, so a line put back later is
  asked about again. A persona that becomes, or stops being, the default has every line, and
  its hosts, wait again.
- **A chat is armed with its allowed lines only.** A waiting or refused line is not armed. A
  chat's call of one is refused in fixed words that name the line and Settings › Sandbox, and
  grant nothing (`persona::line_waits`, `persona::line_refused`, in the words of #10050).
- **One core function decides arming** (`persona::arming`, #10137): the local start, the arrival
  Notice and Settings, and the word a runner start carries all read it.
- **Only the window writes states**, as before: a sandboxed chat cannot write this machine's
  file, and no hook line reaches it. The Notice's one Allow keeps the hosts and every line as
  shown (`persona::allow_all`). A press on one line (Allow, Refuse or Revoke) keeps that line's
  state and leaves the rest as they stand (`persona::keep_line`).
- **A policy that forbids persona tools** still wins: each line shows as locked, nothing is
  offered, and its kept state is left alone, so lifting the policy brings it back.

## Carry-over

An Allow kept before this change (one digest of hosts and tools together) still stands while
its digest matches: the hosts and every line read as allowed, and the next judged read writes
it back as a hosts' Allow plus one allowed state per line. Nobody is asked again on upgrade. One
whose digest does not match grants nothing, and every line waits, as before.

## A runner

A runner start carries what its desktop allowed (#4071). The desktop carries the single digest
only where the person allowed every host and every line, so an older runner, which arms every
tool on that digest, never arms a line the person waits on or refused. How a runner arms one
line at a time is the next amendment's (#10140).

## What stays

- Hosts stay one Allow. An Allow per host is out of scope.
- A pool's standing Allow (#3409) is unchanged.
- A Revoke stops new chats arming the line. A chat already running keeps what it started with
  until it starts again.
