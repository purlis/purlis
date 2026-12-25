### Changed

- **Your phone shows every chat, not only some.** The conversation, report, changes and screen of a
  chat you resumed, one that was open before purlis restarted, or one outside a sandbox now show on
  your phone, with the vault secrets purlis knows shown as `***`, those a `purlis` command read in
  a chat among them (#9917).
- **`purlis secret get --reveal` in a chat prints a value once purlis's window can mask it.** If the
  window can't take the value, it says why and what to do (#9917).
