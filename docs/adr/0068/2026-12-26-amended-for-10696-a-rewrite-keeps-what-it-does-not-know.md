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
2. **What replaces an entry takes over its unknown keys**: an answer given again, a grant moved to
   another workspace, the next hour of a forge budget. An entry that is removed takes them with it,
   and so does a grant that becomes "any persona": that list holds names, with no object to keep
   them on.
3. **Unknown keys are no part of what an entry is.** Two entries that differ only in them are
   equal, so an older build still finds the grant it is told to remove, and never keeps one twice.
4. **`sandbox-grants/<key>.json` has a `version`**, 1 now. A file without one is version 1. A build
   that finds a newer version writes it back unchanged. Where such a file does not read in the
   build's own shape, the build refuses the write and leaves the file alone: it grants nothing from
   what it cannot read, and no longer sets the file aside. It accepts no policy over such a file
   either, so the keyring still holds what the newer build put there.

So a field may be added to any of these files, and an older build carries it. It still does not act
on it: a field that narrows what an entry allows needs a key of its own or a new version, as
`dispatch_mine_in` has.

## Rejected

- **Refusing every write of a newer grants file.** An older build could then count no chat and keep
  no answer beside a newer one, for a file it reads well.
- **Merging the file as JSON around each write.** A list entry has no key to merge by, so it would
  need the same knowledge of each type, in a second place.
