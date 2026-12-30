# ADR 0086, amended: build outputs are cleared with no first yes (2026-12-30)

**Follows the disk plan confirmed by the person on 2026-12-27** ([`docs/disk.md`](../../disk.md), D-DISK-4 and D-DISK-5). Built by #10749. It changes [the amendment of 2026-12-29](2026-12-29-low-disk-clears-unused-build-outputs.md); the rest of that one stands.

**What changes in GL-15.**

- **Clearing waits for no yes.** The yes stays for removing finished folders (#8194). Low disk clears unused build outputs whether or not it was given.
- **Clearing stops one step above low**, always: 105 GB on 1 TB, 30 GB on 100 GB. The earlier stop, one step above the floor, was for the time before the yes, and is gone.
- **An ended chat's `target/` goes after an hour unused, whatever the free space**, merged or not, and its other build outputs only while the disk is low ([ADR 0110's amendment](../0110/2026-12-30-an-ended-chat-s-build-outputs-are-cleared.md)).
- **With room on the disk only an ended chat's outputs go.** That a folder's commits reached its base puts it first while the disk is low, and is no reason by itself. Its clearing at any free space, after the yes, is not switched on.

**While every window is hidden.** V8 pauses polls, and this adds none. A chat that ends leaves one due time, an hour on, for the one folder it left; the sweeper sleeps until then, as it does for its half-hour timer. The run reads that folder and no other. An output used since gives the folder one more due time, an hour after that use. So does a reason that may pass by itself: a build that still runs, or a record, a disk or a list of open chats that could not be read. A folder another chat or a task keeps gives none until a chat ends, and one with no `target/` left, or whose outputs another folder links into, gives none. So with no ended chat's outputs waiting, nothing runs that did not before.

**What holds it.** `the_folder_an_ended_chat_left_is_read_an_hour_later` counts the runs on a virtual clock.
