# Amended 2026-12-25: every change of a runner drains an idle one at once, and an ended sign-in is said once

**Built by #10425, #10428 and #10438.** It widens
[the change of image](2026-12-25-a-change-of-image-drains-an-idle-runner-at-once.md) of the same day,
and leaves the person's ruling of 2026-10-30 (*one runner holds a sign-in at a time*) as it is. Items
1 to 4 are *decided in implementation, to be confirmed* (D-10425-1, D-10425-2, D-10428-1 and
D-10438-4). How a sign-in is renewed is in
[ADR 0067](../0067/2026-12-25-a-wrapped-claude-code-renews-its-own-sign-in.md).

1. **Update runner and Replace runner look at the old runner themselves**, as a change of image does,
   before they say they are done. An idle old runner has handed its sign-ins on by then, and one kept
   for any reason is left to the timer. As the look may copy code for up to *Longest code send*, the
   window sets no wait of its own on either press.
2. **The window says beforehand when sign-ins move**, in the same words for all three presses.
3. **No look removes a runner under a sign-in done in a terminal.** This replaces the end of item 3
   there. `purlis profile sign-in --pool` holds a lock on a file of its own while it runs, so it
   counts for as long as its process lives, and no longer than *Longest sign-in* from when its login
   starts, which the terminal says as it does: a prompt left open would else keep the old runner, and
   its sign-ins, for as long. A tab left open
   after its sign-in ended, was given up or was killed keeps nothing. It is noted before the pool's
   runner is looked up, so a sign-in that a look misses is given the new runner. The runner is not
   asked, so this holds whatever its version.
4. **A sign-in that ended is said once for its pool.** A chat's own harness names the kind of error
   that ended its turn. Where that is a refused sign-in, the Notice that names the profiles to sign in
   again names that one, however many chats stopped. It goes with a sign-in or a sign-out
   the window saw through, or a turn that a chat there ends (which is what takes it off after a
   `purlis profile sign-in` typed by hand), and not by the harness's word that it is signed in, which does not say
   whether the sign-in still works. It is kept in memory: after a relaunch the next refused turn says
   it again. Only Claude Code names that kind of error, so only its profiles are named so. The harness
   still shows its own line in each chat, which purlis does not take away.
   - It is said for every kind of pool: Docker, cluster and native SSH host. A chat on a runner that
     drains, or on an older version kept on an SSH host, says nothing of its pool's sign-ins.
   - A sign-out is no sign-in that ended: the turns that open chats are refused after one name nothing,
     until the profile is signed in again or a turn that began since the sign-out ends.
