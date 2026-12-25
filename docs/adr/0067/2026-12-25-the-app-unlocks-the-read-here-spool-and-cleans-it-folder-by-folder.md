# Amended 2026-12-25: the app unlocks the read-here spool, and cleans it folder by folder

*For #10395. Amends the amendment of 2026-12-22, "a read-here line is kept in a spool the chat's
sandbox allows".*

- **At the floor, a chat in Claude Code's own sandbox can still lock `read-here` and the project's
  folder in it, and the app unlocks them.** The floor writes every folder but the denied ones, and no
  deny can hold these two: a glob in Claude Code's sandbox holds what is below what it matches too, and
  the chat's own folder is below both. Such a chat can set their mode, their flags and their access
  list. The full sandbox refuses it all three.
  - The app runs outside every chat's sandbox and owns both folders. Before it reads one, and before it
    makes a chat's folder in one, it clears the flags that hold it, sets the mode to 0700, and takes off
    an access list that keeps its owner out, one that denies even the folder's attributes too. A list
    that denies only removals shows once a removal fails, and is taken off then. A chat's new folder may
    have inherited a list, so any is taken off it before the chat starts.
  - The mode is set through the folder's handle where it opens. The flags and the list are changed by
    path, since no safe call does it by handle, and only after the name was opened as a folder itself,
    never a link. No sandboxed chat can move either folder or one above it, so the path names it still:
    Claude Code pins every folder above a denied path, which its sandbox run in CI tries. A folder of
    another user's is refused.
  - **This undoes a lock, and does not prevent one.** A chat can lock them again after, and the next read
    or start undoes it again, up to five times in one, with a line in the app's log at most once a
    minute. A chat that locks one over and over with nothing between can keep the app out for as long as
    it runs: lines wait, a line still unread when its chat ends may be lost, and a chat started meanwhile
    may have no folder, which the log says. More tries do not change that: against such a loop, trying
    for a tenth of a second made the folder in fewer than one in five attempts.
  - The app's data folder above the two is not put back at all. A floor chat that shuts it stops more of
    the app than this spool, as before.
  - Considered and not done: writing the floor's one `allowWrite` entry, `/`, as globs for every name
    beside the way to the spool. It would refuse the change itself. It would also add about 15 KB to
    rules whose length has kept commands from starting before, and refuse a floor chat a change of mode
    or times on its home folder and each folder down to the spool.
- **A start's record holds its chat's number.** A key in the hook spool is kept for a number, and a
  folder is named by an id, so one key kept for a chat off the reopen record held up every folder left
  behind. Now it holds up that chat's own. The session host writes the number as it makes the folder.
  The window writes it once the number is dealt, before the program exists. A folder whose record has
  no number waits while any key is kept for a chat off the record, as every folder did.
- **A chat's folder is found by its start's record, then by a listing.** One read lists at most
  262,144 names of the project's folder, so that many names that are no chat's could keep a chat's
  folder from being found. The records are in the hook spool, which no sandboxed chat writes, and each
  names its folder. The listing still finds what is no chat's, and a folder with no record.
- **What cannot be removed is said, and left to the person.** A name that is no chat's folder may be
  held by a flag or by an access list that denies its removal. purlis clears neither: through the
  handle of its folder that takes a call only `unsafe` reaches, and by a path the name can be changed
  for a link between the look and the call. No chat's line waits on such a name, so the gain is tidiness alone.
  The log says how many are left and where, so the person can unlock and delete them.
