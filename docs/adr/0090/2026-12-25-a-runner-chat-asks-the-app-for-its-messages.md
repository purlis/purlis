# Amended 2026-12-25: a chat on a pool's runner asks the app for its messages

**Built by #9718.** Decided in implementation, to be confirmed, but for item 4, which the chat
that dispatched the work chose.

**Why.** The app leaves a message for a chat in `handbacks/said-<n>/` on its own machine and types
only purlis's own line into the chat, whose prompt hook reads the text off disk. A chat on a pool's
runner works in the runner's copy of the project, where nothing is left. Every follow-up to one
arrived as the line alone, and its sender was told it was sent. An answer arrived only because the
`purlis dispatch ask` that waits for it is given the text in the app's reply.

1. **The hook asks the app where nothing waits on its own disk** (`Messages`, a new ask of the
   hook channel). The app answers with that chat's messages alone, as many as one line carries,
   oldest first. The session protocol does not change: it carries hook lines as they are.
2. **Reading is not having** (#8411). The app takes nothing as it answers. The hook says which it
   has once it has printed them (`TookMessages`), so an answer that comes too late loses nothing.
3. **A tell says where its text may not arrive.** For a task on a pool's runner, `dispatch_tell`
   says the follow-up is kept, and why, instead of that it was sent, where the runner's link is
   down or the task's hook has not asked the app for its messages since the app started. A runner
   with an older purlis never asks. `dispatch list` says the same.
4. **`RUNNER_CONTRACT` does not rise.** An update keeps a pool's runner (ADR 0078 as amended
   2026-12-20), so a runner gets this when the person presses **Update runner**. Until then item 3
   tells the sender.
