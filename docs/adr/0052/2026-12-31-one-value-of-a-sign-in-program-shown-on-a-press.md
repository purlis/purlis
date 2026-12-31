# Amendment, 2026-12-31: one value of a kubeconfig's sign-in program, shown on a press

**Amends [ADR 0052](../0052-the-window-may-invoke-only-the-commands-an-allow-list-grants-it.md).**

purlis asks the person before it runs the program a Kubernetes context signs in with, and shows what
the program is handed. The value of an argument named for a credential, of most variables, and of any
text whose address may hold a user name or password, is left out of that question and said to be
left out. A person who has to see one presses Show beside it.

- **`sign_in_program_value` joins `vault_values`.** It answers one such value, which may be a
  credential, to the window. `ipc.rs` pins the list.
- **No link serves it.** It is on the session protocol's `WINDOW_ONLY` list, as are the question and
  the yes to it, so no chat and no other machine reads a value or says yes.
- **It answers one value of the question on screen.** The caller names the question, and a
  kubeconfig that changed since is refused, so the value is of what the person is looking at.
- **It is never logged or kept.** It is the whole value. Only a value that is an address from end to
  end has its user name and password left out, and the window says so.
