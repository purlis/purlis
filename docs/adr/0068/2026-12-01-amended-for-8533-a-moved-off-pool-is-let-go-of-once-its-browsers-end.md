# Amended for #8533, a moved-off pool is let go of once the put back ends its browsers, 2026-12-01

This changes one clause of D-8507-1 (the 2026-12-01 amendment for #8506 and #8507). A runner of a
pool no workspace runs on now that left a browser kept its link for as long as the window ran,
even when the put back ended that browser. It no longer does.

1. **The put back says which left browsers it took back, and a moved-off pool's runner none was
   taken back from is let go of then** (#8533). The put back tells the routing which browsers it
   took back (`SessionHost::browsers_put_back`), and it does so after every end it asked for has
   been answered, since an end is a call over that link. It tells the routing even when nothing
   was left.
   - **A host a restart asked through, of the pool's runner or a draining one.** It is held with
     the browsers it left until the put back answers. It is then let go of, as one that left
     nothing is, unless a browser was taken back from it.
   - **The pool's own host, where the put back made it.** The put back makes one to settle a chat
     kept there (#4590), or to take back one that ran there. It is let go of, and forgotten, unless
     a browser was taken back from it. A later start or fetch there makes a host again.

   An end that failed lets the runner go all the same: nothing tries it again over that link, and
   the next restart, which finds the browser still there, asks again. A put back with no browser
   driver ends nothing, and counts every browser as kept. *D-8533-1, decided in implementation.*

2. **No link a live chat may run over is let go of** (#8524's review). A chat runs over the link
   of the host it is held on.
   - The pool's own host, and one left on a draining runner under the pool's name (#8506), reach
     the runner as the pool.
   - A host asked of a draining runner reaches it as `<pool>/<runner>`.

   So a link is kept while a chat of the pool is held on a host that reaches its runner under that
   name. Two cases keep every link of the pool: a chat whose host is not found, and a record of the
   pool that the put back neither took back nor settled. A chat that stayed on a draining runner
   therefore keeps that runner's link, and the pool's runner now is let go of.

   Nothing starts or fetches between the check and the let-go:
   - The check and the let-go run under the pool's lock, which a start holds while it makes the
     pool's host and records the chat as the pool's.
   - They also run under the fetch lock, waiting for a fetch that is running.

   *D-8533-2, decided in implementation.*

3. **Left open.** A fetch that runs after the put back, for a pool a chat closed there still owes
   branches from, makes the pool's host again, and that host keeps its link until the window quits
   (#8549). The next restart lets it go.
