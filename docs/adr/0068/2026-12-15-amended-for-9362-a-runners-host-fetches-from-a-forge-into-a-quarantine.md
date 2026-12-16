# Amended for #9362, a runner's host fetches from a forge into a quarantine, 2026-12-15

This adds protocol rows to the record (session protocol 1.113), for a runner's host that fetches
commits a window has proven from a forge before anything of them reaches a project's clone
(#9337, phase P5, ticket G2, its runner half). 1.111 is #9608's and 1.112 is #9561's.

1. **`fetch_forge`.** A new command, `Power::Code`: `{project, repo, address, wants:[{role, oid}],
   bases, within, send_id}`. A want's role is `upstream`, `default`, `base-upstream` or
   `base-default`. It is the window's alone at a relay, and link-only at a runner: a runner chat's
   own client is refused it. A host before 1.113 refuses it `unknown_command`. The window asks it
   only of a runner that says it can (item 5), anonymously: no token is sent in this version.
2. **A quarantine.** The host fetches into one bare repository per forge repository under
   `<data>/code-store/quarantine/`, named from the address's parsed parts (a lower-cased host, no
   `..`, no leading dot, `.git` once), and fetches each want by its exact commit, on its own, so a
   want the forge no longer serves costs only itself. Git runs as D6 of the effort says: no
   config but the repository's own, an empty home, no hook, every object checked, no redirect,
   `https` alone, no tag, no submodule, no `FETCH_HEAD`. The repository's config is written back
   to known bytes before each fetch; a repository holding a hook, attributes, an alternate or an
   include, or one a fetch left unfinished (a lock, a temporary pack), is made again from
   nothing, never repaired in place. The host makes `quarantine/` and each folder in it itself,
   through no link, and refuses or clears any it did not make.
3. **What reaches the clone.** Only the ancestry of the wants the quarantine holds, as
   `refs/purlis/forge/<role>`, through a bundle the host alone takes. A `take_code` over the link
   that names such a ref is still refused. The answer names what is held in the clone, which the
   window checks is a subset of what it asked.
4. **`code_fetch_progress`, `code_drop`, `within`.** The host pushes `code_fetch_progress
   {send_id, bytes, phase}` (`waiting`, `fetching`, `checking`, `entering`): numbers and a phase,
   never the forge's words, relayed to `local-ui` only. It ends a fetch whose incoming pack passes
   the bytes it was given, removing the temporary pack, when `within` runs out, and when
   `code_drop` names its `send_id`. A fetch over its bytes is refused `over_size`.
5. **An ability, one order.** `heads_held` and the answers to a link of 1.113 or later say
   `fetch_forge`. The runner's one order of each (project, repository) of the 2026-12-15 amendment
   for #9352 also covers the quarantine repository a fetch writes.

*D6.1–D6.16 and D14.1 of the code-to-runners effort. The first writer of `quarantine/` makes it
itself: the requirement recorded on #9362 from the amendment of 2026-12-15 for #9354.*
