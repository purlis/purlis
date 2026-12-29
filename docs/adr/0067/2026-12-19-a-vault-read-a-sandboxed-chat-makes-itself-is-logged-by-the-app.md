# Amended 2026-12-19: a vault read a sandboxed chat makes itself is logged by the app

*For #9897, left over from #8788. Amends section 5, class 1 (a sandboxed chat never reads a
vault; the app resolves the secret).*

A sandboxed chat still reads a vault in its own process when no app took its `secret exec`. That
happens where the chat names no socket, where nothing listens on it, where the app is older than
the ask, or where the app has not yet set up what runs an exec. The chat's sandbox may then deny
the vault's storage, as it denies `op`'s configuration, and the read fails. That failure happened
in the chat's process, which cannot write the app's log, so the person found no line for it.

- **The chat tells the app, and the app writes the chat's claim.** Before such a read, the chat's
  process sends the app one line on its hook socket (`VaultReadHere`). It names the vault and the
  key names the command asked for. The app writes a warning in its log under
  its own record of the open chat whose token the line carries. The line is worded as what the
  chat says, not as a fact, because nothing the app holds proves the read. It also says whether
  that chat's persona may use the vault. A claim outside the persona is logged, not refused,
  because it is itself worth seeing.
- **Only names the vault holds, and only so many.** The chat sends only names that pass the
  key-name rule (the one a Secret ask takes: ASCII letters, digits, `_`, `-` and `.`, at most 128
  bytes), and at most 64 of them. The app refuses a line that breaks either rule, a chat it has no
  record of, and a vault the project does not register, and writes nothing then. Both limits
  protect the app's log and are never raised. A value typed where a key belongs can still pass
  the key-name rule, and the chat cannot tell, because its sandbox may deny the vault's storage.
  So the app names in its line only those names the vault's own listing holds, and counts the
  others without naming them. A vault the app cannot list holds none.
- **One line per chat per ten seconds.** A chat that sends lines faster has the ones between
  counted, unread, and the count said on its next line. The app checks the chat, the names and the
  vault before it counts, so a line it refuses neither spends a chat's slot nor loses its count.
  Each chat is limited apart, so one chat cannot hide another's.
- **Only a sandboxed chat says it.** The chat's mark decides, or where its process runs once the
  mark is gone, as its forwarding does. The person's terminal, an unsandboxed chat and the app say
  nothing. The chat waits at most half a second for the app to take the line.
- **Where no app listens, no line can be written.** The chat cannot keep the line for later
  either: a hook line the app missed is kept in the chat's spool, and the chat's sandbox denies
  the spool. That case still has no line (#9961), and the command's own refusal (#8788, #9896) is
  what the chat and the person read.
- **A listing tells nothing.** `secret list <vault>` reads here only when the chat could not reach
  the app at all, which is exactly when no line can be sent, so it sends none.
- **Nothing a sandboxed chat may do widens.** `secret list` and `vault list` are already answered
  by the app (qw385, #1430), with the key names of a vault the chat's persona may use. `vault
  verify` and `secret audit` read a vault's storage, so they stay the person's (#1969). The
  refusal names the Vaults panel and the person's own terminal. No new route reads a vault for a
  chat.
