### Fixed

- **Pool setup finds Docker on more machines, and waits for you to approve a sign-in.** On another
  machine it also looks for Docker Desktop, OrbStack, Rancher Desktop, Colima and Lima in your home
  folder there. While a sign-in waits it says to approve it in your SSH agent, or touch your
  security key, and gives you 2 minutes in place of 30 seconds.
- **A machine without Docker is added with the same care.** A refused sign-in says what to do
  before anything is installed, the install shows how long it has run, and the key page says what
  your SSH knows of the key. A machine that is already a pool is refused before the install. A
  `LocalForward` or another forward in your SSH settings no longer stops it.
- **Pool setup picks up after an add that failed or was stopped.** Check again goes on with the key
  you confirmed, and what a stopped add left on the machine no longer blocks its name.
- **No machine is picked for you.** The first host of your SSH settings was picked and kept unasked.
  A Docker context of this machine is no longer offered as another machine.
- **What Docker and SSH say is shown on its own line, without an address's user or password**, also
  where the address is written in percent escapes, holds a space or has no scheme. Where your SSH
  trusts an authority for a machine, setup says so, and that purlis can't check the key by it.
- **A Docker socket is used as it was judged.** Where the first one isn't trusted, the next trusted
  one that answers is used.
