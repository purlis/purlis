# The host is a project's home, and a phone has a scope of its own, 2026-12-17

[ADR 0134](../0134-a-project-has-one-home-and-every-client-attaches-to-it.md) calls the session
host that is in charge of a project its **home**, and admits a phone as a client of it. Two things
here change with it. Neither is built yet.

- **§1, what stays in the app.** V22a's item 9, that the app keeps reading the plane's files and
  writing its settings itself, holds for the window while it has not moved. It does not hold for a
  client on another device, which reads only what the host answers. The window moves to reading
  through the host a screen at a time.
- **§5, the scopes.** A paired phone is a scope of its own, not `remote-link`, which stays a
  peer device through a connector. Its credential is the phone's own device key, checked against
  the key pinned at pairing, and it has no uid to check. It may see what waits, read, answer an ask
  once (allow once, deny, reply), send a chat a message, stop a chat and start one by name. It
  reaches no vault value, shell, terminal input, setting, rule or re-arm. Answering asks is
  therefore an `approval`, `local-ui` and phone capability, and still never a chat's.
