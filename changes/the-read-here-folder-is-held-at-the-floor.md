### Security

- **A chat at the sandbox's floor can no longer change the folders that hold chats' vault-read
  lines.** At the floor, a Claude Code chat could change the mode and flags of the folder above its
  own, which the app then had to put back. Its sandbox now refuses that, as the full sandbox does. The
  folders above it, such as the home folder, keep their mode and flags too, and what is in them stays
  as writable as before (#10395).

### Fixed

- **A folder left behind by an ended chat no longer waits on another chat.** purlis now keeps which
  chat each vault-read folder is of, so one chat that may still run holds up its own folder alone. A
  chat's folder is also found however many other files are beside it, and the log says where a file is
  that purlis could not remove (#10395).
