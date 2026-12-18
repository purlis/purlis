# Amended 2026-12-16: the drain's carry also seeds the successor's code

**Built by #9359**, decision D13 of the code-to-runners effort. It amends
[2026-10-30](2026-10-30-a-sign-in-follows-a-pools-runner-only-once-the-old-one-is-idle.md),
whose item 2 begins: "**Only each harness's sign-in file is carried, and nothing is carried
through this machine.**" Item 2 now holds for sign-ins. Code is carried too:

1. **When.** As an idle old runner is drained, just before its sign-ins are carried and it is
   removed, and outside the lock starts wait on. A seed that fails is logged (`code_seed`) and
   never holds the drain back.
2. **What.** The committed branches (`refs/heads/*`) of each workspace repository the old
   runner's host lists (`repos_held`) whose project this desktop keeps. No snapshot, no config,
   no hook, no work tree, not the project's own repository. Each object is checked as it
   arrives. A runner a chat ran on without the sandbox is seeded all the same.
3. **Where from.** The home volume the old runner's own container mounts, the container
   labelled with this desktop's device. A volume found by name is never read.
4. **In what.** The carry's container shape, running the image's `purlis seed-code`: no
   network, the runner's seccomp profile, user and no capability, a read-only root, the two
   home volumes alone, the pool's memory, for at most the pool's `codeSendTime`. The
   predecessor is paused while its code is read; one that cannot be paused seeds nothing. The
   image's git must be 2.45 or later.
5. **One writer.** The new runner's host is asked first, and a repository it takes a send of
   (`busy`) or holds already is left out. The host's turn is not held while the container runs;
   the seed publishes each repository by one rename and leaves alone what is at its place.
6. **Nothing is carried through this machine.** That sentence of item 2 stands.

ADR 0078's 2026-10-20 ruling that a drained runner is "removed, container and home, once no chat
is left on it" is unchanged: the seed runs before the removal.
