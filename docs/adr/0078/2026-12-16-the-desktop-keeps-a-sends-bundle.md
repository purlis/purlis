# Amended 2026-12-16: the desktop keeps a send's bundle, and names its tier

*Built by E4 (#9356) of the code-to-runners effort (#9337), under its decision D10.* The
amendment of 2026-11-29 (a reconnect asks the runner what code it holds) ends:

> What is remembered stays in this run of the app only, in memory, as before: it names no store and
> no tier (ADR 0069).

That stays true of what the window remembers the runner holds. The bundles are two new stores:

1. **The desktop's kept bundles**, `<app data>/code-kept/`: Machine, device-bound, rebuildable.
   For each runner, project and repository, the bundle of the last start's send and what it was
   cut against. A later send of the same work goes under the same send id and resumes, so a raised
   limit or a second Start sends only the rest. It goes once taken, at Cancel (the runner is told
   `code_drop`, at once or before anything else on the next link), when what it carries or leaves
   out changes, after 24 hours, or when its project is closed. At most 2 GiB, the oldest first.
2. **The runner's partials**, `<data>/code-store/partials/`: Machine, device-bound, rebuildable.

Both stand in section 8's table of stores with these rows.

The kept time, the desktop's bound and two partials a repository are fixed numbers, each with its
record (`purlis_core::codelink::kept::MEASURED`); none is measured yet.
