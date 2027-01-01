# ADR 0086, amended: what a removal keeps is bounded (2027-01-01)

**Row D4** says every store that grows is bounded, and names the stores. The Repos view map (#7990) adds stores of its own. Built by #8161; the rule is design §3.6's.

**The stores, and what bounds each.** `every_new_store_is_bounded` has a row for each, and fails for a store with no row.

| Store | Bound |
| --- | --- |
| `removed-folders/` | a month's file goes 30 days after the month ended |
| `removing/<mark>.jsonl`, its lock | 30 days after the mark ended; while it is under way or cannot be read, kept |
| `removing/<mark>.restore.jsonl`, its lock | with its mark |
| `trash/<mark>.manifest` of a mark set aside | with its mark, which stays while its folder is there, or cannot be told to be gone |
| `trash/<mark>.walk` of a mark set aside (#8170) | with its manifest; each new one replaces the one before |
| `removing/<mark>.lock` with no mark | 30 days by its id |
| `removing/open/` | one marker for each open mark, made again from the marks |
| `folders-seen.json` | one entry for each folder git lists |
| `folder-sizes/`, `folder-readings/` | the folders that are there, and that git lists |
| `reserve`, `clock.json`, `sweep-consent.json` | one file each, never expired |

The hidden refs, `refs/purlis/removed/<id>`, are in the clones and go 30 days after their id's time, or once their removal has ended where that is later. The trash's own folders go as they are deleted (`the_trash_keeps_only_what_retention_allows`). The merge watch's watermark is its own ticket's row.

**When.** Once a day at most, after a run the sweeper makes anyway, so no timer is added and V8 stands. Nothing expires until the clocks have been seen to agree, and every age is read as at the pass a day before: a clock that jumps, by any amount, has a day to be put right before anything goes.

**When a folder counts as gone.** Only where the folder that held it was reached and has no such name. In a trash, the whole `trash/<mark>/` gone counts too, since that folder is purlis's own for the one removal. A disk that is not connected, or a folder above it renamed, leaves it unknown, and what is kept of it stays. Recovery asks the same before it writes `deleted`.

**What that costs.** The first expiry on a machine comes about two days after purlis first runs there. A project that is never open expires nothing, and nor does a runner's copy of one.
