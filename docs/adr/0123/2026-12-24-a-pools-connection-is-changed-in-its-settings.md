# Amended (2026-12-24): how a pool's machine is reached is changed in the pool's settings

Records the choice that [#10265](https://github.com/purlis/purlis/issues/10265) made, on the
person's words of 2026-12-24: every setting of a pool can be changed without its setup's steps,
and a pool that is there never offers those steps again. It changes §3's Check and trust again and
adds a way to change §2's route. The rest of this record stands.

## What changes

- **A pool on another machine can be reached at another address**, by another route, with another
  key file or other TLS files. Until now only its pin could change, and another address meant
  removing the pool and adding it again.
- **Check and trust again is in the pool's own Settings, under Connection**, not in Pool setup. It
  is the same two presses as a changed address, with nothing typed.

## What holds, as for a new pool

1. **The machine is met first, and nothing is kept.** The person sees the key it shows, or its
   certificate's authority, and what they confirm is met again and held to.
2. **The engine passes every check of a pool of the pool's image** before the new route is kept. A
   check that fails leaves the pool as it was.
3. **The owned mark (§5) stays only with the pin it was given for.** Another key clears it.
4. **The Docker context's name (amended 2026-11-14) stays only with the route it was read as.**
5. **It is kept only where the pool is still reached as it was when the person began.** While its
   runner is being changed, or where another change was kept first, this one is refused.

A new pool's setup keeps a machine of its own, which this neither reads nor writes.

## The runner is not moved

Where the new address is another machine, the pool's runner stays on the old one, with what chats
left in it. The pool then says that it has no runner on the engine it is reached at, and its Notice
offers Make the runner again. A pool on this machine's Docker offers none there: Docker was pointed
elsewhere, and is pointed back. Nothing on the old machine is removed: purlis may no longer reach it. The page says so before
the person changes anything.

## What this does not cover

A pool on this machine's Docker has no connection to change, and does not become a pool on another
machine. A cluster pool is claimed in its cluster (ADR 0078), and this route is not its own.
