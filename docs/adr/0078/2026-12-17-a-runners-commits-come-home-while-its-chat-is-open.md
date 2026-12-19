# Amended 2026-12-17: a runner's commits come home as they are made, and its task's report says where they are

Amends §7 (code to the runner and back) and the amendment of 2026-12-14. Issue #9796.

1. **The runner's host says each commit it makes for a chat in a branch folder.** A line of the
   hook channel goes to the window beside the commit's answer. It waits for nothing and nothing
   answers it. **It is a prompt to fetch and no more**: it names its chat and no commit, branch or
   folder, since the window takes none of those from a runner as fact. It is another kind of the hook lines the session
   protocol already carries, so the protocol's version does not move: a window older than it drops
   the line, and fetches as the chat ends, as before.
2. **The window fetches that chat's workspace from its pool then, and again as its task
   reports**, with the chat open. Neither the commit nor the report waits on it. One fetch runs at
   a time and one waits for each pool at most, whatever a runner sends and however fast: what asks
   while one waits is added to it. Fetches that commits ask for are ten seconds apart for each
   pool, and a commit made sooner is fetched once they are over. The guards on
   moving the branch here are those of 2026-12-14, unchanged.
3. **The task's report says where its last commit is**, in purlis's own line beside the branch's:
   on the branch here, here but not on the branch, not fetched yet, or not known, where the window
   has heard of no commit (an older runner's, or a window started since). It is read from this
   machine's clone once a fetch begun after the runner's word has finished with no failure. That
   the chat still runs, and so may commit more, is no failure of it.
4. **A chat's own fresh runner is not asked while the chat is open.** Its work comes back whole as
   its program ends (#4569).
