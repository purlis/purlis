# Amended 2026-12-31: a runner finds whether network policies are enforced

It adds to the amendments of 2026-10-29 on each person's namespace and of 2026-10-31 on the mint
port, and keeps everything else in them.

1. **The operator's pod answers on two ports used for nothing else**, 8444 and 8445. Each closes a
   connection as it takes it: nothing is sent, read or logged of it. Only the namespaces the
   operator made for runners may reach them, 16 connections at once and 4 from one address, on a
   task apart from the operator's own work. A NetworkPolicy of its own lets them in, apart from the
   one the chart's values add rules to: a policy's ingress list is replaced whole, so the plain
   manifests applied over such an install would otherwise take those rules away.
2. **The operator makes a third NetworkPolicy in a runner namespace, `purlis-network-try`**: the way
   out to port 8444 of its own pod. The policy on runner namespaces holds it to that exact shape.
   No policy of a runner names 8445.
3. **The desktop runs one fixed command in its own vouched runner**: 8444, 8445, then 8444 again,
   and once more where the policies may not be applied yet. 8444 alone answering is enforced, both
   answering is not, and anything else is not checked.
4. **The answer only informs.** Nothing opens, closes or loosens by it. It counts for 24 hours, for
   its own cluster and operator pod.
5. **A Pool's status names the operator pod and its address**, the address only where it is in a
   range the pinned upstream's default policy leaves out. The kind run holds those ranges to the
   policy the pinned controller makes, so moving the pin checks them again.
