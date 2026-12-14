# Amended 2026-12-15: a runner's code store is its host's, and keeps no runner

*Built by E3b (#9354) of the code-to-runners effort (#9337), under its decisions D6.1 and D10 and
design §5 (P3).*

1. **One folder holds what a runner's host keeps of code on its way into a project**:
   `<data>/code-store/` in purlis's data home, with `partials/` (what a send the link ended
   under brought, kept by its send id, so a later send carries only the rest) and `quarantine/`
   (one bare repository per forge repository, which a forge fetch writes before anything of it
   reaches a project's clone). Only the host writes it, and no chat reaches it (ADR 0067, as
   amended the same day). Its tier is Machine, device-bound, rebuildable: the window holds every
   byte of a send, and the forge every object of the quarantine.

2. **A fresh runner's proof leaves it out.** The amendment of 2026-11-03 (a fresh runner's proof
   leaves out purlis's own homes and looks through its data home), item 2, reads:

   > Left out: each store purlis keeps there itself, by name at the data home's top (the plane
   > format's stores, and the homes it makes for chats), the mark of the first program and a
   > transfer's scratch (`.code-<random>`) beside the projects, and each repository listed on
   > its own.

   `code-store` is one of those stores, named at the data home's top
   (`purlis_core::codelink::held::PURLIS_KEEPS`), so a runner that kept a partial of a resumed
   send, or a forge repository's quarantine, still goes. Nothing in the store is a task's work:
   a chat neither reads nor writes it, so no task's work can be there.

   *Residual, stated:* a host from before this amendment held no denial of the folder, so a
   chat under it could have made `code-store/` and saved a task's files in it, and a host of
   this version started later on the same runner (an SSH runner's new version beside the old,
   or a restart in the same pod) leaves the folder out by name. This is the window every name
   added to the left-out names has had, and `cache-homes`, which chats write, is left out by
   name at any version. It closes once no runner runs a host from before this amendment; the
   folder is written by no host before E3a, so a host that finds it before writing it could
   also be made to count it, and that is left to E3a, the first writer.

3. **The relay still carries no code stream over.** Its header said a transfer the link ended
   under "is refused, and the window sends it again". That still holds of the relay: a resume is
   a new command on a new stream (D10, r1 B14). What the runner keeps of the ended transfer is its
   host's, in the store above, never the relay's, and the header now says so.

*As built (E3b):* `purlis_core::codelink::store` names the folder and its two stores;
`codelink::held::tests::a_fresh_runner_that_resumed_a_send_still_goes` holds item 2, and
`every_store_the_plane_format_names_in_the_data_home_is_left_out_of_its_walk` holds the name to
its row in `docs/plane-format.md`. The partials are first written by E3a and the quarantine by
G2; this lands before either.
