### Fixed

- **A pool set up for Docker on another machine over TLS is made on that machine** (#11242). If you
  pressed **Trust this machine only** and then **Create the pool**, Pool setup made the pool on this
  computer instead, and didn't say so: its chats ran in this computer's Docker. **Trust and create
  the pool** in one press was right, and so were pools over SSH. To check a pool you have, open it in
  Settings › Pools: it says **Docker on** and the machine's name. If it says **Docker on this
  machine**, remove it and add it again. Removing it deletes what its chats left on it.
