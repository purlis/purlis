# Amended 2026-12-30: a window takes back the chats a home started

*Amends ADR 0134 (#10618), what it said on 2026-12-28 of what a run was handed, and the lines of ADR
0126.*

- **The home keeps the chats it starts in a file of its own**, `app/chat-records/home.json`, before
  each one's program runs, and starts none it cannot keep. The record of open chats stays the
  window's alone to write. A chat goes from the file as its start fails or it is closed. It is in the
  folder every sandboxed chat is denied, and holds no secret, no message and no title.
- **A window that opens the project takes each back as it runs**, matched by its number and its run,
  after what its own record names. It starts none by that file. One that the closed chats' record
  holds under the same id and number was closed since: it is not taken back, and ends.
- **A window ends a program it does not know only when neither its own record nor that file names
  it**, a chat being started among them. Where that file or the closed chats' record cannot be read it
  ends none, takes none back by it, and says so on the project's row. A chat the person drops as they
  start the project fresh ends all the same.
- **A project is held while a chat is being started in it**, as it is while one runs: a home left
  meanwhile lets go of it once that start has failed.
- **Each line of `app/chat-handed/<number>.names` names the run it was handed in**, under its seal,
  where the process that wrote it knew which. The end of a run takes off that run's lines, those of
  the runs the home knows came before it, and those that name no run. A line of a later run stays.
- **A start that failed forgets what it was handed itself**, whether or not it took up its own
  conversation, and nothing of an earlier run. An earlier run that ended meanwhile is over then, unless the
  start was to go on with its conversation: what it was handed then goes with a later run, also where
  it ends after that start failed.
- **The chats the home's file names count as open as a window opens the project**: for what is swept
  by age, for the dispatches of chats that are gone and for the worktrees of ended dispatches. Where
  that file cannot be read, none of these takes anything away.
- **A number is its start's until the start is over**, also where whoever asked for it is no longer
  answered.
