# A Colima or Lima socket is found, and a dead one is passed over, 2026-12-31

This note adds to item 2 of *Each run of docker gets a checked copy of its settings*
(2026-10-20, D-2752-6) and changes no ruling: a context is still never read, and a socket is still
used only where no chat can put another in its place (item 3). **Decided in implementation, to be
confirmed.**

1. **After the installers' sockets, each Colima and Lima machine's is looked for**:
   `~/.colima/<machine>/docker.sock` and `~/.lima/<machine>/sock/docker.sock`, `default` first, then
   by name. Both folders were held from chats already. Before this, a running Colima read as a
   Docker that isn't answering unless `/var/run/docker.sock` was linked to it.
2. **Where several sockets are there, the first an engine listens on is used.** An engine that
   ended leaves its socket, or the system's link to it, behind, and that hid a live one. A socket is
   passed over only where it leads nowhere or refuses the connection as one nothing listens on. With
   none live, the first there is used, as before, so what is said is about it.

*Rejected:* using the socket of the context picked on Connect. It would be the context's endpoint,
which D-2752-6 doesn't read. A picked context on this machine still means this machine's Docker.
