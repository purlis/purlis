# Amended 2026-12-26: a rewrite keeps the fields it does not know

_Amends "The files both write" of [the amendment for #10478](2026-12-26-amended-for-10478-a-window-and-its-host-know-each-others-build.md).
#10696._

That amendment lists the files a window and a session host of different builds both write, and
which of them drop a field the older build does not know. None of them drops one any more.

## Decided

1. **A build that rewrites a shared file keeps every key it does not know**, on the object the key
   was on. This holds for `app/spool/keys.json`, `app/dispatches/<id>.json`,
   `sandbox-grants/<key>.json`, `machine.json`, `purlis-op.json`, `save-branch.json` and
   `forge-budget/<account>.json`. Each stored type has a flattened field for them
   (`purlis_core::unknownkeys::Unknown`), as `forge-accounts.json` had already.
2. **An answer that replaces an entry starts without its unknown keys.** They were on the answer
   before it: an approval given again, a grant moved to another workspace, a tool line pressed
   again. Every other entry, and the file itself, keeps its own. An entry only moved or carried on
   keeps them: a grant set aside or given back, an Allow rewritten by line, the next hour of a forge
   budget. An entry that is removed takes them with it. What `save-branch.json` keeps of one save
   branch goes whole, its unknown top-level keys included, when another takes its place.
3. **Unknown keys are no part of what an entry is.** Two entries that differ only in them are
   equal, so an older build still finds the grant it is told to remove, and never keeps one twice.
4. **`sandbox-grants/<key>.json` has a `version`**, a whole number, 1 now. A file without one is
   version 1. **A build that finds a newer version treats the file as read-only and grants nothing
   from it**, whether or not it reads in the build's own shape: no vault, host, folder or dispatch,
   and the accepted policy counts as broken, so it is strict. Every write is refused and the file
   is neither changed nor set aside. A policy is not accepted over it either, so the keyring still
   holds what the newer build put there: that is checked under the file's lock, before the keyring
   is written.
5. **A `version` that is no whole number makes the file unreadable**, as any other damage does: it
   grants nothing, and the next write sets it aside.

So a field may be added to any of these files, and an older build carries it. It still does not act
on it. A field that narrows what an entry of the grants file allows therefore needs a key of its
own, as `dispatch_mine_in` has, or a new version. A new version does not narrow the entry by itself:
it works because of point 4, by which an older build grants nothing at all from the file.

## Rejected

- **Writing a newer grants file back at its version, where it reads here.** The older build would
  go on granting from entries whose meaning may have changed. The cost of refusing is that it counts
  no chat and keeps no answer for that project until it is updated.
- **Merging the file as JSON around each write.** A list entry has no key to merge by, so it would
  need the same knowledge of each type, in a second place.
