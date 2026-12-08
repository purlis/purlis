### Security

- The check that purlis owns its seal key keeps no copy of the key before it has proven it is
  its own. A key another program put in the keychain can no longer become purlis's key, and a
  copy an older version's check left behind is never used: purlis says it cannot trust its seal
  key, and **Make a new key and accept** replaces it.
