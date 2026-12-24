# Amended 2026-12-25: the app unlocks the read-here spool, and cleans it folder by folder

*For #10395. Amends the amendment of 2026-12-22, "a read-here line is kept in a spool the chat's
sandbox allows".*

- **At the floor, a chat in Claude Code's own sandbox can still lock `read-here` and the project's
  folder in it, and the app unlocks them.** The floor writes every folder but the denied ones, and no
  deny can hold these two: a glob in Claude Code's sandbox holds what is below what it matches too, and
  the chat's own folder is below both. Such a chat can set their mode, their flags and their access
  list. The full sandbox refuses it all three.
  - The app runs outside every chat's sandbox and owns both folders. Before it reads one, and before it
    makes a chat's folder in one, it clears the flags that hold it, takes off an access list that keeps
    its owner out, and sets the mode to 0700. A list may deny the owner even the folder's attributes, so
    that is undone before the folder is looked at. As it makes a chat's folder it takes any list off,
    since one that denies only what is made there would shut the new folder.
  - The mode is set through the folder's handle where it opens. The flags and the list are changed by
    path, since no safe call does it by handle, and only after the name was opened as a folder itself,
    never a link. No sandboxed chat can move either folder or one above it, so the path names it still.
    A folder of another user's is refused.
  - A chat can lock them again after. That costs the next read one more repair and hides no line, since
    every read and every start does this first.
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
