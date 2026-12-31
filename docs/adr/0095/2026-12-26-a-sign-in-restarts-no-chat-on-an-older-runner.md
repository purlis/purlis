# Amended 2026-12-26: a sign-in restarts no chat on an older runner

**Built by #10687 and #10688.** Items 1 to 3 are *decided in implementation, to be confirmed*
(D-10687-1, D-10687-2 and D-10688-1). They narrow items 1 and 3 of
[a chat stopped at a refused sign-in carries on by itself](2026-12-26-a-chat-stopped-at-a-refused-sign-in-carries-on-by-itself.md).

**Why.** A pool that gets a new runner keeps the older one until its chats end. A sign-in is made on
the new one, while the conversation of a chat on the older one stays there. Starting that chat again
because of the sign-in put it on the new runner without its conversation, and ended its run.

1. **A chat on a runner that drains is left open.** The one list of the runners that drain
   (`signinsended`) decides both that its refusal is not the pool's, and that a sign-in on the pool
   does not restart it. It is read as the restart is owed and again as it is made, since the pool may
   move on in between. The chat's tab says that it was left, and to end it and press *Resume* right
   away: that carries its conversation over or says why it can't (#9798), and the older runner may be
   removed soon after its last chat ends. purlis carries nothing over by itself here. An older
   version kept on a native SSH host is judged the same way.
2. **A doubt leaves it open too.** Where the chat's link does not say which runner it reached, the
   chat is left while its pool has a runner draining, and so it is where the pools can't be read:
   a restart ends a run, and a chat left open loses nothing. It is looked at again at its next
   refusal.
3. **A refusal of a chat from before the sign-in is named only after its pool is asked.** The
   window's notice names the profile where the pool's runner says that it is not signed in, or
   can't be asked, unless a sign-in was made meanwhile. Where it says that it is, nothing is named; a notice another refusal put up
   stays, since the harness's word does not show that its sign-in still works.

A *Restart* the person presses does not look at the chat's runner yet (#9815).
