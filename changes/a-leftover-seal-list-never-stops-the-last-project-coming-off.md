### Fixed

- **A leftover list of replaced projects in the keychain no longer stops the last project from
  coming off the list.** purlis now deletes its own list even when macOS keeps the leftover, and
  names the item to delete in Keychain Access instead of saying "press again" every time. When
  another program's keychain item keeps purlis's seal key out, pressing Accept now offers Make a
  new key and accept. It no longer asks you to unlock the keychain, which would not help.
