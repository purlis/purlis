### Fixed

- **A chat that locks the folder of vault-read lines no longer keeps the app from reading them.** At
  the sandbox's floor, a Claude Code chat can lock the folder above its own with an access list. Some
  such lists were not undone: one that hid the folder's details from the app, one that shut only the
  folders made in it later, and one that kept ended chats' folders from being removed. The app now
  undoes these too, as it did the folder's mode and flags, and says so in its log (#10395).
- **A folder left behind by an ended chat no longer waits on another chat.** purlis now keeps which
  chat each vault-read folder is of, so one chat that may still run holds up its own folder alone. A
  chat's folder is also found however many other files are beside it, and the log says where a file is
  that purlis could not remove (#10395).
