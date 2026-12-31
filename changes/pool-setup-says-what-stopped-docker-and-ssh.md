### Fixed

- **Pool setup says what really stopped it, for Docker here and on another machine.** A jump host
  or VPN that is down is no longer called a refused sign-in, so the pool comes back by itself once
  the machine answers. A Docker that doesn't answer is shown with its own words, as is a runner
  image that couldn't be downloaded. A refused sign-in says what to do about an SSH agent only your
  shell knows.
- **Pool setup finds a running Colima or Lima.** It looks for `~/.colima/<profile>/docker.sock` and
  `~/.lima/<instance>/sock/docker.sock`: the `default` one first, then the others by name, and
  Colima before Lima. One that has stopped is passed over. A Colima or Lima kept in another folder
  is not looked for, and purlis doesn't read which Docker context you picked.
- **Setting up Docker on another machine no longer gets stuck.** Open Docker's install page opens
  it and says why it is needed, Trust and create the pool shows what it is doing and for how long,
  and a name you can't use is refused before the machine is contacted. purlis finds Docker there
  with `fish` or `csh` as the login shell, and compares the machine's key with a known one of
  the same type first; a known key of another type is told too, and a key your SSH marks as
  revoked is warned of.
