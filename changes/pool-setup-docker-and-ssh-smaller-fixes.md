### Fixed

- **Pool setup finds Docker on more machines, and waits for you to approve a sign-in.** On another
  machine it also looks for Docker Desktop, OrbStack, Rancher Desktop, Colima and Lima in your home
  folder there. While a sign-in to the machine waits it says to approve it in your SSH agent, or
  touch your security key, and gives you 2 minutes in place of 30 seconds. A jump host's own sign-in
  has less, and so has the check before a chat connects to a pool.
- **A machine without Docker is added with the same care.** A refused sign-in says what to do
  before anything is installed, the install shows how long it has run, and the key page says what
  your SSH knows of the key. A machine that is already a pool is refused before the install. A
  `LocalForward` or another forward in your SSH settings no longer stops it. A second account on a
  pool's machine can be a pool of its own.
- **Pool setup picks up after an add that failed or was stopped.** Check again goes on with the key
  you confirmed, and what a stopped add left on the machine no longer blocks its name.
- **No machine is picked for you.** The first host of your SSH settings was picked and kept unasked.
  A Docker context of this machine is no longer offered as another machine.
- **What Docker and SSH say is shown without an address's user or password**, also where the address
  is written in percent escapes, holds a space, has no scheme or names an image by its digest. What
  Docker says is on a line of its own. Where your SSH trusts an authority for a machine, setup says
  so, and that purlis can't check the key by it.
- **purlis uses the Docker socket it checked.** Where the first one isn't trusted, the next trusted
  one that answers is used, and Pool setup names both.
- **Quitting purlis doesn't wait for a connection to another machine that is still being opened.**
