# Amended 2026-12-30: a slow cluster's runner is waited for, and a refused one is not

Adding a cluster pool waited 5 minutes for the operator to vouch for the runner, then deleted the
claim and forgot the pool. A cluster that adds a node and pulls the runner image takes longer than
that, so the add could never succeed there. One failed read of the claim ended the wait too, and
what the operator refused a runner for was never shown.

1. **`vouchWait` defaults to 20 minutes**, from 5. A pool whose limit the person set keeps it.
2. **Time a runner waits for a node or for its image isn't counted**, as its Claim's `Ready` says
   (`Scheduling`, `Pulling`). The whole wait is never longer than the most the limit can be, 60
   minutes. An image that can't be pulled is counted: no wait mends it.
3. **A read that fails is asked again** until the wait ends, and the last failure is said then. A
   statement that doesn't verify, or is about another claim, still ends the wait at once, and so
   does a Claim that is gone, one the cluster says this person may not read, and a kubectl that
   can't be started.
4. **A refusal ends the wait once it has stood 75 seconds**, and its reason is what the window
   says. The operator looks at a Claim it refused again after 60 seconds, so one that has stood
   longer was looked at twice. The reason is the Claim's `KeyPublished` condition, which the
   operator already writes. Time in which the reads fail isn't the refusal's. A Claim that is held
   up for another reason (over its quota, its pool gone, a policy not in force, an error upstream)
   is given the pool's own wait. So is one whose objects the operator could not apply, which it
   tries again: that has a reason of its own, `NotApplied`, and a desktop tells it by its words
   where an older operator says `NotVouched`.
5. **None of this is trusted**: a Claim's conditions are not signed. They only lengthen or shorten
   the wait, and the signed statement is still what pairs a runner.
6. **A fresh claim no record holds is taken for a crash's after 2 hours**, from 1, since a start may
   now wait 60 minutes for its runner. One a start on this machine is making now is never taken for
   one, however old: the machine may have slept on the way.
7. **Removing a pool still being added is refused at once**, since the add may take an hour.
