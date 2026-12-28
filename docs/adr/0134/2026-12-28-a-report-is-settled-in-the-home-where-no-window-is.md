# Amended 2026-12-28: a report is settled in the home where no window is there

*Amends "Consequences": what the window decides today has to move into the home. This is part of
#2226, under #10606.*

- **What a chat's report, stop or end comes to is one rule in the core**
  (`purlis_core::taskreport::comes`). The window and the home each ask it, and carry out its answer.
- **With no window there, the home takes a task's report and a chat's session record.** The report
  is left for the chat that asked, or for its workspace where that chat is not there, and the
  dispatch's record ends with it.
- **Whose task a chat is comes from what a window told the home**, never from a file. A home that
  was told of no chat, as one started again with no window is, takes neither.
- **A window says for each chat whether the home may settle it** (`ChatFacts::settles_here`): not
  one it is stopping or has cancelled. A window from before this never says so, and its chats'
  reports wait for a window, as before.
- **A ticket is good once, on its own connection, and only with the side that minted it.**
- **It is the home's to settle or the window's, never both.** A window that takes the project waits
  for a report being settled. The dispatch's record keeps that its home settled it
  (`settled_at_home`), so the word stands over a restart of either, and a window looks there before
  it decides anything of that task.
- **A task whose program ends with no window there, and with no report, is told of at once** to the chat
  that asked, where that chat reads. Otherwise it stays owed on its record, as before.
- **The home ends no program for a report, and closes no tab for a session record.** A window that
  is back does, as it does for a report it took itself.
- **A report sent again because its home stopped before recording it is read once.** The file it is
  left in is named by which settlement it is, and the same words of the same settlement, still
  unread, are replaced. Where the chat that asked had read the first already, it reads it twice.
- **A Smart close whose session record the home wrote is finished by the window that asked for it**,
  as it comes back. A window that does not know of it, since purlis started again meanwhile, keeps
  the tab and tells the person so, with the way to close it.

**Not here:** the end of a task's wait on its request. Only a window watches the forge, so a request
that merged or closed meanwhile is found, and the wait ended, once one is back.
