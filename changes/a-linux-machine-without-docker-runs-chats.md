### Added

- **A Linux machine you reach over SSH can run your chats without Docker.** Pool setup offers it
  beside Docker and a cluster: type its address, check the key it shows, and purlis installs itself
  in your account there. `purlis pool add <name> --on ssh://<machine> --native` does the same. Each
  chat runs in a systemd scope of its own, as your account, with the tools and sign-ins the machine
  already has; purlis sends none of this machine's sign-ins there. The machine needs systemd
  and Linux 6.12 or later (#10266, #720).
