# Amended for #10845, a lost start is asked of before it marks a runner for good, 2026-12-28

[The amendment for D-2050-27](2026-10-28-a-docker-pools-runner-lets-the-browser-engine-make-its-sandbox.md)
counts a start whose answer was lost as a chat that ran without the sandbox, for as long as the
runner is kept. A pool that was busy for a moment had to be made again, and a machine without
Docker, which stays the same runner, could not sign in again at all. **Decided in implementation**
(D-10845-1 to D-10845-4).

1. **A lost start leaves its pool untrusted at once, and only until its runner says what the start
   did.** An answer is lost where the link to the runner went, and where the runner did not answer
   within the pool's answer wait. The start is kept beside the marks, by its run, with its chat, its project, that project's
   folder and when it was sent, and counts as a mark all the while. purlis asks the runner's host
   ([ADR 0068's amendment](../0068/2026-12-28-amended-for-10845-a-host-says-what-a-start-came-to.md)),
   as soon as the start is lost and again whenever the project is held there, also after purlis was
   started again. It asks for the folder the start was sent for alone, since a runner answers each
   clone of a project for its own starts, and it asks a runner that drains too. Only the host's word that nothing started, or that the chat started under
   landlock, bubblewrap or seatbelt, takes it away. That is the word an answered start is believed
   on. *D-10845-1.*
2. **Anything else makes it a mark like any other**: the chat ran without the sandbox, or the host
   cannot say, since it was started again or no longer has a record of it. No answer is not an
   answer: purlis asks again, and the pool stays untrusted. Where the pool keeps more than one
   runner, one that cannot say may not be the one that was sent the start, so the pool stays
   untrusted until one is left. *D-10845-2.*
3. **"This holds for good" is said of a mark, not of a lost start.** A mark is still let go of only
   with its runner: a Docker pool is made again, and a machine without Docker keeps it. *D-10845-3.*
4. **A mark says which chat set it, when and why**, so that the window and `purlis pool doctor` tell
   "purlis is checking what it did" from "chat 7 ran there without the sandbox". What it says is
   never what decides whether a runner is trusted. *D-10845-4.*

A runner whose host is older lists only the programs it has. One it lists under this start's run
says how it runs. One it does not list may have ended, so five minutes after the start was sent the
mark holds.

*Rejected:* letting a mark be cleared by hand. Nobody can see what a chat outside the sandbox
left on a machine. *Rejected:* taking a program missing from the host's list as never started, since
a chat that ran and was closed is missing from it too.
