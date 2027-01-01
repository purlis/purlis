# Amended (2026-12-31): a refused sign-in is one the machine made, and a refused download says why

Corrects two rows of §7's table and how §2's probe is run. The rest of this record stands.

## What changes

- **SSH accepts the sign-in.** ssh ends the same way for a key the machine doesn't take and for a
  jump host or VPN that is down. purlis says the sign-in was refused only where the machine,
  contacted again right after, shows its trusted key. Where it shows none, purlis says the machine
  didn't answer, or, where it does, that its key couldn't be checked, with what ssh said of the
  sign-in. A made pool keeps trying then. The words also name the way out
  for an SSH agent only the person's shell sets: `IdentityAgent` in `~/.ssh/config`. purlis doesn't
  read the login shell's environment.
- **The image can be pulled there.** The finding ends with what Docker said, on a line of its own
  marked as Docker's, cleaned and cut as other text from outside is and without an address's user or
  password, since a refused registry sign-in or a missing image isn't mended by
  reaching the registry.
- **The probe runs under POSIX `sh`** whatever the account's login shell is, as the forward's
  holder does (amended 2026-11-12). Its answer is behind a marker, so a line the shell's start file
  prints isn't taken for the socket.
