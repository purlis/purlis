# Amended 2026-12-19: a vault read a sandboxed chat makes itself is logged by the app

*For #9897, left over from #8788. Amends section 5, class 1 (a sandboxed chat never reads a
vault; the app resolves the secret).*

A sandboxed chat still reads a vault in its own process in two cases: a `secret exec` that no app
took for it, and a `secret list <vault>` that no app answered. That happens where the chat names
no socket, where nothing listens on it, or where the app is older than the ask. It also happens
for a `secret exec` from an app with nothing that answers it. The chat's sandbox may then deny the
vault's storage, as it denies `op`'s configuration, and the read fails. That failure happened in
the chat's process, which cannot write the app's log, so the person found no line for it.

- **The chat tells the app, and the app writes the line.** Before such a read, the chat's process
  sends the app one line on its hook socket (`VaultReadHere`). The line says which command read
  the vault, the vault's name and the key names the command asked for. It carries no value. The
  app writes a warning in its log under its own record of the open chat whose token the line
  carries. A chat it has no record of, a vault the project does not register, or a key name with
  a control character is refused, and nothing is written. The answer changes nothing the command
  does.
- **Only a sandboxed chat says it.** A `secret exec` goes by the chat's mark, or by where its
  process runs once the mark is gone, as its forwarding does. A listing goes by the mark alone,
  as its ask of the app does. The person's terminal, an unsandboxed chat and the app say nothing.
- **Where no app listens, no line can be written.** That is the one case the app's log still has
  no line for, and the command's own refusal (#8788, #9896) is what the chat and the person read.
- **Nothing a sandboxed chat may do widens.** `secret list` and `vault list` are already answered
  by the app (qw385, #1430), with the key names of a vault the chat's persona may use. `vault
  verify` and `secret audit` read a vault's storage, so they stay the person's (#1969). The
  refusal names the Vaults panel and the person's own terminal. No new route reads a vault for a
  chat.
