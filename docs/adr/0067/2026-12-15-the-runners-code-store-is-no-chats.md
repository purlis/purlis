# Amended 2026-12-15: the runner's code store is no chat's

*Built by E3b (#9354) of the code-to-runners effort (#9337), under its decisions D6 and D10 and
design §6 (P3).* Section 5's second class reads:

> 2. **purlis's integrity state is denied to chats:** the audit directory and the device key, and
>    every chat's hook spool but its own. `purlisd` is the only writer of the first two.

and the class has held, beside them, what purlis keeps in its data home and reads back to
decide: the forge repos' object caches ("a held push's base read through an alternate"), the
forge item cache, the lock's stores, the requests that wait in a merge queue and the notes of what
a start wrote. This amendment adds one more folder to those the class always denies:

- **`<data>/code-store/`, the runner's code store**, with everything below it: `partials/`,
  what a send the link ended under brought, kept by its send id, and `quarantine/`, one bare
  repository per forge repository that a forge fetch writes. It is denied to every chat, reading
  and writing, under every spelling of the data home, by its own compiled denial
  (`Class::Integrity`, `Access::ReadWrite`, everything below it), **held before the folder
  exists**: a chat started before its host first makes the folder finds it held once it is
  there, and no chat makes it, or a link in its place, first.

*Why:* the store is what a project's clone on a runner is built from, past every check a send
makes. A chat that wrote a partial would choose bytes the host then takes as the window's; one
that wrote the quarantine would plant an object, a hook or a setting a credentialed fetch then
runs with; one that read the quarantine would read what a forge credential fetched. File modes
are no guard: the host and its chats are one user (ADR 0078, as amended 2026-10-17, item 1). A
compiled denial is, as for `object-cache/`.

*As built (E3b):* the denial is `purlis_core::sandbox`'s, beside the other data-home stores, on
`purlis_core::codelink::store::DIR` in each folder `Homes::data_homes` names.
`sandbox::tests::the_runners_code_store_never_reaches_a_chat` holds it in every harness's
compile on both systems, and on Linux
`a_runners_chat_reaches_neither_its_link_key_nor_what_holds_it` tries it from inside the real
wrap at the full sandbox and at the floor: the store is neither made nor reached before the host
makes it, by a chat already running as it is made, or once it is there, in `partials/` and
`quarantine/` alike. Both stores are written by later parts of the effort (E3a, G2); the denial
lands first, so neither is ever written unheld.
