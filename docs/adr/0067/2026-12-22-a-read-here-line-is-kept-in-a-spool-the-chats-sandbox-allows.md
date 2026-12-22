# Amended 2026-12-22: a read-here line is kept in a spool the chat's sandbox allows

*For #9961, by the person's ruling of 2026-12-21 ("a spool the sandbox allows"). Amends section
5, class 1, as amended 2026-12-19, which said that a sandboxed chat's read-here line is lost
where no app listens.*

A sandboxed chat tells the app before it reads a vault in its own process (`VaultReadHere`,
#9897). Where no app listens on its hook socket, that line was lost: the hook spool is denied to
the chat's sandbox (#7178). The person found no line for the read. Now the line is kept for the
app.

- **One folder per chat, keyed by its token.** The chat keeps the line in
  `<state>/read-here/<folder>/`, beside the project's `app/` folder. `<folder>` is derived from
  the chat's token, as the hook spool's key is. Only what holds the token, or the key the app
  keeps for it, can name the folder. Beside a socket that is not the project's own, nothing is
  kept.
- **Names only, never a value.** A kept line is the line the chat would have sent, with its
  number, the vault and the key names, but it keeps only the names the vault holds. The app names
  only those of a line it hears live. A name the vault does not hold may be a value pasted where a
  key belongs, and a file on disk would keep it. Where the chat cannot read the vault's names, it
  keeps none, and the line still says which vault was read. It is signed with the chat's spool key
  over a label of its own, so it is never taken for a hook line or a queued message.
- **Bounded on write and on read.** A folder holds at most 32 lines, each at most 16 KiB. One past
  either is refused as it is written. The app reads no more than that of a folder, however it came
  to hold more, and removes the rest unread. Both limits protect the app's log and are never
  raised.
- **The one path the sandbox opens.** Every sandboxed chat is denied the whole `read-here` folder,
  for reading and writing, in the integrity class. Its own folder is then given back after that
  denial. In purlis's own profile, on macOS and on Linux, the chat may read its folder, make a file
  there and write that file. It may not remove, rename, link or change the mode of one, which is as
  close to append-only as the profile can say. Seatbelt cannot tell an append from a write, so a
  chat can still rewrite a line of its own, which only spoils its own claim. Claude Code's own
  sandbox holds `denyWrite` over `allowWrite`, so there the folder is denied to reads, and the
  chat's own folder is named in `allowRead` and `allowWrite`. A chat at the full sandbox writes
  nowhere outside its own folders, so it writes no other chat's folder. A chat whose folder holds
  the state folder, or a chat at the floor, could only write into a folder whose name it cannot
  list, read or work out without that chat's token, and a line it put there would not check.
  The session host makes the chat's folder before the chat starts, since the chat may make nothing
  above it. No other path becomes writable, and every other hook line a sandboxed chat misses
  stays lost, as before.
- **Read as the chat's claim.** The app reads the spool as a project opens and each time it hears
  from a chat. A line is taken only from a folder that a key the app issued names, under that key,
  naming that chat. The app writes it in its log as what the chat reported, never as something it
  saw, with the checks a line heard live has: the key-name rule, at most 64 names, a vault the
  project registers, and only the names the vault holds named. The chat may have ended since, so
  its persona is not said. Anything else in a folder is removed, and the log says so.
- **An app that answers and refuses has it refused.** A line the app hears and refuses is not
  kept. Only a line that no app heard is kept.
