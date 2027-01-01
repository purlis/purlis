# Amended for #10269, a runner's chats outlive its host, 2026-12-25

§3 has a host that goes end every chat, and the next one settle what a crash left. The amendment
for #724 gave a runner's host to its machine's service manager, and §7 names systemd's descriptor
store as a possible later addition. This builds it, for a runner's host that systemd keeps. §3 and
its amendments stay as accepted everywhere else: the window's own host, launchd's, a container's
and one started by hand end their chats as they did. Each item is **decided in implementation,
confirmed by the person on 2026-12-27** (D-10269-7 to D-10269-15).

1. **A restart or a crash of the host leaves its chats running, and the next host takes them
   back.** Each keeps its process, its id and number, its run, its note, its hook token and its
   sandbox, and has its share of the runner's memory (#10429). A window that comes back finds it as
   it finds any chat. *D-10269-7.*
2. **systemd keeps, for each chat, its terminal, the two listeners of its sandbox's proxy, and
   what the next host must know of it** (`FDSTORE=1`; `FileDescriptorStoreMax=512`,
   `NotifyAccess=main`). They are handed over as the chat starts and as what is known of it
   changes, never only as the host stops, so a host that is killed loses none. A chat past what
   systemd keeps for one host is not kept, which is said, and ends with its host.
   *D-10269-8.*
3. **What is written down is kept in memory alone**, in an anonymous file in the same store. It
   holds the chat's hook token and prompt key, which no file on disk has. It goes with the unit.
   *Rejected:* a `0600` file in the host's folder. *D-10269-9.*
4. **Whole, or not at all.** A chat is taken back only where its process is the one that was
   started, its terminal came back, its folders are still folders, and its proxy answers again on
   the ports it had. Otherwise it is ended and settled as a crash's, as every chat was before. A
   sandboxed chat never runs with part of its sandbox gone: until the next host is there, its
   proxy carries nothing. After that it carries none of the machine's own ports until its window
   takes the chat back, and a host allowed for one attempt is forgotten (Q278). A host the person
   kept blocked stays blocked from the first connection, and a change of what a chat reaches is
   answered only once systemd has it. None is taken back while every agent is stopped, by the
   host's own switch or by a `purlis stop --all` written while no host ran. One that is not taken
   back keeps its turns, so they can still be undone. *D-10269-10.*
5. **Only a restart leaves them.** As the host hears `SIGTERM` it asks systemd what the unit's job
   is. A restart leaves the chats, and ends each browser. A stop, a remove, the machine going down
   and any answer it cannot read end them as a quit (#6700). *D-10269-11.*
6. **A chat that ran on has no exit code to read**, as only a program's parent is told it. Its run
   ends `completed` where its session said first that it was over, and `failed` otherwise, with
   the code recorded as `lost` (V27b). A window is told "exit code not known" where a signal's
   name goes, so the session protocol keeps its version, and shows the chat as done or failed by
   the same rule. *D-10269-12.*
7. **The hook socket is bound again, not kept.** A sandbox lets a chat reach it by its path, and a
   hook that finds nobody there spools its line, which the next host records under the chat's run.
   *D-10269-13.*
8. **The screen is handed over too**: with its history and its terminal modes as the host
   restarts, and without history, at most 10 s old, where it was killed. What the chat wrote
   meanwhile is read after it, up to what the system holds, and the chat is asked to draw again.
   *D-10269-14.*
9. **What only the host that composed a chat knew is not rebuilt.** Until the chat is restarted, a
   `purlis secret exec` in it is refused, and says to restart it, and its forge route is not
   reached, whether its desktop carried it or the host made it over a token of its own (#10267).
   Neither falls back to anything wider. What it was not told yet of a process ended for want of
   memory is lost. *D-10269-15.*

**A host installed before this has nothing kept for it.** Its unit is written again only as a
version is installed, so its chats still end with it.
