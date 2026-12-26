# Amended (2026-12-24): a pool's own image, and a cluster pool's context, are changed in its settings

Records the choice that [#10265](https://github.com/purlis/purlis/issues/10265) made, on the
person's words of 2026-12-24: every setting of a pool can be changed without its setup's steps. It
changes what the amendments of 2026-10-20 (04) and 2026-12-20 say of a team's own image. The rest of
this record stands.

## A team's own image

**The person moves a pool to a team's own image, from one to another, or back to purlis's**, naming
it by its digest in the pool's settings. Until now a pool of a team's own image was never moved, and
a rebuilt image meant adding the pool again.

1. The image is held to the runner image contract first, as Pool setup holds one. What it lacks is
   said, and the pool stays as it is. purlis's own image is refused here, since its digest does not
   say which of its two kinds it is: those are chosen by kind.
2. The runner is made beside the old one, which keeps its chats until they end, then drains: the
   same change as between purlis's two images.
3. **purlis still never moves such a pool itself.** No update, and no start of the app, does.

## A cluster pool's kubeconfig and context

**The person gives a cluster pool a changed kubeconfig, or another context of it.** It is kept only
where it reaches the same Pool, in the cluster and under the operator key the pool pins, so the
runner, its claim and the pin stay as they are. The pool's own copy of the context is replaced whole.
The logins opted in on the pool are bound to its context's name, so another name asks about each
again.

Its Pool, its namespace and its operator key are not changed: they say which runner is claimed, and
another of any of them is another pool.

## A machine without Docker

**The person reaches a native SSH host (amended 2026-12-23) at another address, or with another key
file, and trusts its host key again**, in the pool's settings. Until now that meant removing the
pool, which ends its chats, and adding it again.

1. The machine is met first and nothing is kept. The person confirms the key it shows, and it is met
   again and held to that key.
2. **It has to be the same machine.** purlis links to the pool's own purlis by the new way, held to
   the device id and link key the pool pins, and only then keeps it. Another machine is refused, and
   the page says to add it as a new pool.
3. The runner, its chats and the profiles chosen for the pool stay as they are.
