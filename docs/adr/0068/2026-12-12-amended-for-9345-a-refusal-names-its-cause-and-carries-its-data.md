# Amended for #9345, a refusal names its cause and carries its data, 2026-12-12

This adds protocol rows to the record (session protocol 1.109), for the retries of a send of code
that follow it (#9337, phase P2, ticket D1).

1. **`Refusal.data`.** The record's refusal is *"a code a program reads, and a sentence a person
   reads"* (`session::Refusal`, ADR 0068 §4). It gains an optional `data` field, written only
   where it holds something, that carries the numbers and ids its sentence names: `needs` and
   `free` in bytes, a `reason` word, and `oids`. A program reads them from `data`, never from
   `why`. A window before 1.109 ignores the field and shows `why`, as the promise's rule for a
   field a later minor adds says; a relay before 1.109 drops it as it passes a refusal on.
2. **A runner's typed refusals of a send of code.** Where the runner's host said `not_started`
   for every failure of a transfer, it now says `no_room` (data `needs`, `free`: measured before a
   byte is kept, or a disk that filled), `came_short` (the stream ended short of the length its
   client named, 1.103), `out_of_time` (the transfer's time ran out) and `missing_base` (data
   `reason`: `prerequisite` where a commit the bundle needs is not held, `objects` where it is
   and an object of its tree is not; `oids`: those commits). `missing_base` is decided before
   anything is taken, from the bundle's own prerequisite lines and git's exit status alone, never
   from git's words: git takes a bundle whose base commit's tree is missing and leaves a
   repository it cannot check out. Every other failure stays `not_started`.
3. **The relay's own codes.** The 2026-11-30 amendment for #3833 kept *"one the relay never
   handed to a link is still `not_started`"*. Of those, a command for a link that is down and
   being linked again is now `not_linked`, and one for a link that stopped is `link_stopped`
   with data `reason`: `gone`, `host_key_changed` or `refused`. A changed key keeps
   `key_changed`. A command on a client link that has already ended keeps `not_started`
   (D-3833-2). The window counts `not_linked` and `link_stopped` among the refusals that say
   nothing started (#3702).
4. **Said only to a peer that knows them.** A host tells a link of a version before 1.109
   `not_started` in place of each of the six codes, with its sentence and no data: the one gate is
   where a reply is written to a link, so a runner gates on its link to the relay and a relay on
   the window's link to it. A relay before 1.109 keeps today's reading: it says `not_started`,
   which a window takes at its word, as the 2026-11-30 amendment's item 4 said for 1.101.
5. **`heads_held` answers what the runner can do.** Its answer, `code {heads}`, gains
   `abilities` (`typed_refusals` in 1.109), answered only to a link of 1.109 or later, from which
   the window learns what the runner can do. A relay before 1.109 drops the field, and the window
   reads none.

*D-9345-1, decided in implementation, as design §4 and decisions D8.4 to D8.7, D8.11 and D10.6
of the code-to-runners effort set it.*
