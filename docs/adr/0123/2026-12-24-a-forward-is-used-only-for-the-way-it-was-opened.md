# Amended (2026-12-24): a forward is used only for the way it was opened

Follows from [#10265](https://github.com/purlis/purlis/issues/10265), which lets a pool's address
change. It adds to §8 and to the amendment of 2026-11-17 (a forward's lock never outlives its ssh).

## Why

A pool's forward is found by the pool's name: one socket, one lock, whichever machine it leads to.
While a pool's address could not change, that was enough. Once it can, the forward held to the old
address still answers, so the next run for the pool would be handed the machine it left.

## What holds now

1. **The holder writes the way it forwards in the lock's file**: the address, the key file and the
   pinned host key's fingerprint. No secret is among them.
2. **A process uses a held forward only where that is the way it wants.** One it holds itself is
   closed and opened again.
3. **One another process holds is asked for.** The asker writes the way it wants in a file beside
   the lock, `wanted`. The holder reads it as it watches its ssh, five times a second, and lets go.
   The asker then takes the lock, removes `wanted`, and opens its own.
4. A lock's file that is empty was made by a purlis from before this, and is shared as it was. Where
   that one leads to the address the pool left, the pinned engine check refuses it, and the pool says
   its machine is not the one trusted until that older purlis ends.

What this process kept of the pool's old way, a failure it was waiting out and an engine it had
checked, is forgotten when the new way is kept, so the new address is tried at once.
