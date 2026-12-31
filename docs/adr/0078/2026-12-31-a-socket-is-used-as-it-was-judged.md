# A socket is used as it was judged, 2026-12-31

This note adds to item 3 of *Each run of docker gets a checked copy of its settings* (2026-10-20,
D-2752-6) and to *A Colima or Lima socket is found, and a dead one is passed over* (2026-12-31).
**Decided in implementation, to be confirmed.**

1. **A socket is used as it was judged.** The path a socket's trust is read on is the path docker is
   given. One longer than this system's sockets can be is refused, saying so.
2. **A socket that isn't trusted gives way to the next trusted one that answers.** Where none does,
   the first refusal is what is said. Where one does, it may be another engine than the one the
   person's own `docker` reaches, so Pool setup names both sockets before a pool is made there, and
   the log does too.
