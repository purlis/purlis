# Amended 2026-12-26: a chat stopped at a refused sign-in carries on by itself

**Built by #10472.** Items 1 to 4 are *decided in implementation, confirmed by the person on
2026-12-27* (D-10472-1 to D-10472-4).

**Why.** When a profile's sign-in on a pool's runner can no longer be renewed, every chat there on
that profile stops, and signing the profile in again from the window left each of them stopped:
its program holds the sign-in it was refused on, and `/login` inside a runner's chat signs nothing
in. The person ended such a chat to get it back, and lost it.

1. **A sign-in seen through by the window starts those chats again.** A sign-in the window drove,
   or watched in its own shell, owes each such chat the one restart there is (`Chats::restart`), on
   its conversation. Its first message says that the profile is signed in again and that it is to
   carry on. No program is typed into.
2. **Only a chat its own harness said was refused for its sign-in**
   (`Detail::sign_in_refused`, #10438), by the harness's own category of the error and never by
   what it printed. A chat stopped by any other error is left as it is, and so is one that has
   moved again since.
3. **Once for each refusal, and never by another chat's turn.** A chat that was open as the profile
   was signed in may still hold the old sign-in, and be refused only at its next turn. purlis then
   asks the pool's runner itself whether the profile is signed in, and starts the chat again, once,
   only where it is: the chat's own word that it was refused starts nothing. A chat whose turn has
   ended well since holds a sign-in that works, so a refusal after that waits for the next sign-in,
   as does a chat refused on the new one too. That another chat ended a turn on the profile starts
   none: a chat that is always refused would otherwise be started again at each of the other's
   turns.
4. **Kept in memory alone.** After a relaunch, or a sign-in made in the person's own terminal,
   which the window does not see, *Restart* on the chat is the way back: it is still open.
