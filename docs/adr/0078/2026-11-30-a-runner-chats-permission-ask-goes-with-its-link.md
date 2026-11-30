# Amended 2026-11-30: a runner chat's permission ask goes with its link

**Built by #3800** (map #7180, M79), left over from #3408 under spec #2041. It extends item 11
of the amendment of 2026-10-26 (*a runner chat's tool Ask goes once its command has gone*) from
a runner chat's `secret exec` to its permission asks. It is *decided in implementation, to be
confirmed* (D-3800-1 to D-3800-3 in the pull request).

When the link to a pool's runner goes down, the runner lets go of every line it handed on
(`link_down`), its harness's permission hooks among them. Until now the window ended the
runner's `secret exec`s there, but kept each permission ask it held for a runner chat until it
was answered or its deadline passed, though nothing on the runner waited for its answer.

1. **The ask goes as one whose host said it left.** The window's relay lets go of every
   permission ask it holds that came over the link whose runner was lost
   (`Heeding::lost_its_host`), through the same hand-back a host's word that the hook left
   uses (`Heard::Left`). No second path holds or ends an ask. The asks are kept by the link they
   came over and the number they were handed on as, since a host numbers its lines on each link.
   An ask is known from the moment its line is taken, in the order the lines came, as a `secret
   exec` is (#2571), and is held on a thread of its own. A link lost in between marks it, and it
   is let go of as it is held, never raised, or withdrawn at once if the window raised it
   meanwhile (D-3800-1).
2. **An answer afterwards reaches nothing and says so.** The ask is withdrawn with its own
   reason, `Refused::LinkDown`: *"the link to this chat's runner went down, so nothing waits for
   this answer; the chat's own prompt decides it in its pane"*. A hook that went away is still
   `Withdrawn`. Nothing is sent to the runner (D-3800-2).
3. **A host lost further on is a hook that went away.** A relay that hands a lost ask on to
   the window before it tells it as closed, never as timed out, so the window withdraws it and
   does not keep it as lapsed and answerable (D-3800-3).

An ask answered in the moments before the window hears that the link went down is still sent,
and its runner, which no longer holds the hook, does nothing with it. That is the same
over-record class as item 11.
