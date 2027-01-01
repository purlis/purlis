# Amended 2026-12-30: an ended chat's folder leaves the runner once its work is fetched

Amends §7 (code to the runner and back), after the amendments of 2026-12-29. Issue #10328, built
as D-DISK-9 of [`docs/disk.md`](../../disk.md) says. The session protocol gains `let_folder_go`. It
also replaces the last point of ADR 0090's amendment of 2026-12-23: a folder of an earlier task is
now removed for a later one where nothing in it would be lost.

1. **The desktop says what it has fetched, and the runner's host decides.** The request names the
   project, workspace, repo, folder and branch, and the commit the desktop has. The host looks on
   its own disk, at that moment. A wrong removal loses work and a folder kept too long only costs
   disk, so in any doubt the folder stays.
2. **"Fetched" is a commit in the person's own repository.** The desktop's own ref for that pool and
   branch is at it, all of its history that no remote has is there, and a local branch reaches it. A
   commit the desktop was only told of, one held back, and one it failed to keep are not fetched. So
   where the person has not taken the commits onto a branch yet, the folder stays until they do.
3. **What keeps a folder**: an open chat, or a closed one whose program has not gone; any program
   whose working folder is in it; a branch at another commit, HEAD on another branch or on none; an
   uncommitted change; a file git was told not to look at; a stash of that branch; an ignored file
   neither a build nor the harness wrote, such as `.env`; a merge, rebase or other git operation; a
   lock; a build; commits only its own refs or its HEAD's log reach; a submodule or nested
   repository with work of its own; a folder the host knows no ended chat of; and anything that
   cannot be read. The answer says which, with file names and never a file's contents. Its build
   outputs still go as the amendment of 2026-12-29 says.

   A program is judged by its working folder alone, not by the files it has open. One whose
   working folder is on the `proc` filesystem itself is in no branch folder, though nothing above
   it can be read. A browser's sandbox leaves its programs so: on a Docker pool's runner, those
   of an open Chrome stood in the `/proc` folder of a process that had ended, and without this rule
   an ended chat's folder stayed there.
4. **The names come from the link.** Each is held to the shape purlis gives it, and the folder must
   be one git lists in that project's clone, in its own place and no link. Where the desktop names
   no folder, exactly one must be on the branch; two, or one that cannot be read, are kept.
5. **It is `sweep`'s removal**, with its mark, trash and last look, and no second way to delete. The
   branch goes with the folder only while it is still at that commit, compared and deleted in one
   git step. Each removal is a line in the runner's event log.
6. **When it is asked**: as the last chat in a branch folder ends, at each fetch that settles, and
   before a task starts on a branch. A folder kept is asked about again after ten minutes, or once a
   chat ends. A chat's own runner is never asked: it goes whole, and its chat started again there is
   sent no branch (#4569).
7. **Before a start, the person's own branch must have the commit**, since the new task starts from
   that branch: a commit home on another branch only is not enough. The folder goes before the code
   is sent. Where it stays, the start is refused as before, and says what the folder still holds.
8. **Nothing races.** A chat's start and a removal hold each other off in the host, as a start and a
   clearing do, and the desktop asks for no folder it is starting a chat in. Requests and clearings
   go one at a time; a request waits up to 20 seconds for its turn, and then the folder is kept. A
   desktop that goes away changes nothing: the host finishes alone. A host that stops half way
   settles it as it next takes the project up: it finishes a removal only where the mark is this
   one's own and the folder is already in the trash, and releases the rest.
9. **Older versions.** A runner that does not know the request keeps its folders, and the desktop
   says nothing. A desktop that does not send it has nothing removed.

**Limits.** Where a chat amended a commit, the first one is only in the folder's log of HEAD, so the
folder stays. A hibernated chat ended at the desktop is not told to the host (#7630), so its folder
stays. A removal finished after a restart writes no line in the event log.
