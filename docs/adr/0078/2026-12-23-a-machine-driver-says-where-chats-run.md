# Amended 2026-12-23: a machine driver says where chats run

**Ruled by the person on 2026-12-23** (rulings 13 and 15 on #7180). **Built by #10264.** It adds
one interface to this record and changes none of its layers. Items 3 to 5 are *decided in
implementation, to be confirmed* (D-10264-1 to D-10264-3).

**Why.** Docker and the cluster each had a path of its own from the window down to the command a
link runs, so each thing done to a runner was written twice. Three more ways to run a chat are
coming: native on a host over SSH, a container per chat and a pod per chat.

1. **One contract, `purlis_core::driver::Driver`, is what every way to run chats meets.** Its
   verbs are prepare, start, attach, list, runs, stop and update, each on one pool. Sessions, the
   sandbox policy, the push gate and the window sit above it. They hold a **place** and the link
   to it.
2. **One conformance suite takes a driver** (`every_driver_passes_one_conformance_suite`), and a
   driver is done when it passes all of it. It begins with *a chat starts within its time budget*:
   5 seconds, with the image pulled. It runs on Docker today; the cluster has no rig there yet.
3. **`attach` answers a connector as data** (§2): the command, the check made before each
   connection, what each run is given and the key to expect. The session host runs it. So a driver
   gives reachability and never identity, and it opens nothing itself. *Decided in implementation,
   to be confirmed* (D-10264-1).
4. **Moving files is not a driver's verb.** The ruling lists it among the contract's verbs. Every
   driver meets it the same way, over the link `attach` gives, on the code streams that already
   carry a branch folder in and work out. A verb of the driver's own would be a second path for
   the same bytes, past the checks a code stream makes. *Decided in implementation, to be
   confirmed* (D-10264-2).
5. **`stop` ends a chat's own place and leaves a shared one.** Today only a cluster's fresh runner
   is a chat's own. A container or a pod per chat ends the same way. *Decided in implementation,
   to be confirmed* (D-10264-3).

Today's two drivers, `OnDocker` (this machine and another one, ADR 0123) and `OnACluster`, run
what the pools ran before them, and nothing a person sees changes. What only one kind of pool has
stays with that kind: its setup steps, a sign-in on its runner, removing it and draining it.
