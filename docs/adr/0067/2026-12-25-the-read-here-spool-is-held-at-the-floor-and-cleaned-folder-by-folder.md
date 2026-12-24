# Amended 2026-12-25: the read-here spool is held at the floor, and cleaned folder by folder

*For #10395. Amends the amendment of 2026-12-22, "a read-here line is kept in a spool the chat's
sandbox allows".*

- **At the floor, a chat in Claude Code's own sandbox changes neither `read-here` nor the project's
  folder in it.** Their mode, flags and access list were left to the app to put back, since the floor
  writes every folder but the denied ones. A deny cannot hold them: a glob in Claude Code's sandbox
  holds what is below what it matches too, and the chat's own folder is below both. So for a chat with
  a folder, the floor's one `allowWrite` entry, `/`, is replaced by globs for every name beside the way
  to the spool, and the chat's own folder. What is on the way is in none of them.
  - Each folder above the spool, up to `/`, is on the way too. A floor chat no longer changes the mode,
    flags or times of those folders themselves: `/Users`, the home folder, `~/Library`,
    `Application Support` and the app's data folder. What is in them stays as writable as it was.
  - The globs have the limits the amendment of 2026-12-22 names: none holds a name that first differs
    from the way in a control character, nor one that first differs in one of a few marks, such as `^`,
    where that is all that tells them apart. Such a name beside the way is not writable at the floor.
  - Claude Code lets a chat write the folder it works in. A chat that works in a folder above the
    spool, such as the home folder, can still change the two.
  - Where a name on the way holds a character a glob cannot leave out (one past ASCII, a bracket, a
    quote, `*`, `?`, `^`, `!`, a brace or a backslash), the entry stays `/`. The app puts the two
    folders back there, as before, and wherever else it finds them changed.
  - The floor's rules gain at most 80 KB with a folder, and the full sandbox's 64 KB as before. The
    limit on the whole, 768 KB, is unchanged.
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
