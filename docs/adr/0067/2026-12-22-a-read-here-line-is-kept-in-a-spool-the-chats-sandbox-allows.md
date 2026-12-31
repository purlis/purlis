# Amended 2026-12-22: a read-here line is kept in a spool the chat's sandbox allows

*For #9961, by the person's ruling of 2026-12-21 ("a spool the sandbox allows"). Amends section
5, class 1, as amended 2026-12-19, which said that a sandboxed chat's read-here line is lost
where no app listens.*

A sandboxed chat tells the app before it reads a vault in its own process (`VaultReadHere`,
#9897). Where no app heard that, the line was lost: the hook spool is denied to the chat's
sandbox (#7178). The person found no line for the read. Now the line is kept for the app.

- **One folder per start of a chat, in the app's data folder.** The chat keeps the line in
  `<app data>/read-here/<clone key>/<chat id>.<name>/`. It is outside the project because Claude
  Code's own sandbox holds `denyWrite` over `allowWrite`, and denies a chat the project's whole
  `.purlis` folder: a folder in there could never be given back. `<name>` is derived from the
  chat's prompt key, the one secret of a chat that whoever composes its start holds. The id is written
  as the number its 128 bits are, in 39 digits: a glob for the names beside one that holds a `Z`, as a
  ULID may, would leave some out, and digits keep the rules short. The ruling
  asked for the chat's token, but the host issues that only after a window has composed the start.
  The name cannot be guessed, but it is no secret: a Claude Code chat's stands in its settings file,
  which other chats can read. So nothing rests on it. One function makes the folder, for a start the window composes and
  one the session host composes alike, before the chat runs, and the start names the folder to the
  chat in `PURLIS_READ_HERE_DIR`. A chat has no folder, and keeps nothing, where its hooks do not
  report on the project's own socket, on a pool's runner, and on Windows.
- **Names only, never a value.** A line holds the chat's number, the vault, and the keys the
  `secret exec` read, taken from the vault's own answers once it has read them. A read that fails or
  is stopped keeps a line that names no key, since what was typed for one may be a value. No
  vault's program is run to write the line.
- **Each line is signed twice, over a label of its own**, so it is never taken for a hook line or a
  queued message: with the chat's spool key, which says whose number the line may give, and with the
  key of the start that kept it. That second key is derived from the start's prompt key, and the
  folder's name is an HMAC under it. Whoever makes the folder keeps the key, with the persona the
  start runs as, in the project's hook spool.
- **Bounded on write and on read.** `secret exec` keeps at most 32 lines in a folder, each at most
  16 KiB. A chat can make any number of files there without it, so the reader is bounded apart: one
  read looks at 64 names of a folder and reads at most 32 lines. What is no line among them (a
  folder, a link, a pipe, a file too long, a line that does not check) is removed, never opened
  through a link and never waited on. What is past them waits for the next read. These limits are
  never raised.
- **The one path the sandbox opens.** A sandboxed chat is denied the whole of `read-here`, for
  reading and writing, in the integrity class, and its own folder is given back.
  - In purlis's own profile, on macOS and Linux, the grant follows the denial: the chat reads its
    folder, makes plain files in it and writes them. It makes no folder, link or pipe there, and
    removes, renames and changes the mode of nothing. Seatbelt cannot tell an append from a write,
    so a chat can still rewrite a line of its own, which only spoils its own claim.
  - In Claude Code's own sandbox, on macOS, a denied folder cannot be given back in part. For a chat
    with a folder, the `denyWrite` entries of `read-here` itself are replaced by globs for the other
    names in it and in the project's folder, and no other entry changes. Its Edit rules are replaced
    the same way, since Claude Code holds a sandboxed command to those paths too. The chat's folder,
    and each one above it, cannot be moved. Inside its own folder the chat may write anything, folders
    and links included, by a command or by its Edit tool. Reads stay denied but for the chat's own
    folder, which its commands read, and the Read tool is denied all of it.
  - How Claude Code reads those globs is measured, by its own sandbox run in CI on the version purlis
    supports. They are all that keeps a floor chat's commands out of the other folders, and the Edit
    tool, which no sandbox holds, at either level. So a chat on a newer Claude Code, on one older than
    2.1.357, the oldest measured, or on one that does not say its version, is given no folder: the
    whole spool stays denied to it and it keeps no line.
  - macOS lowercases the regex Claude Code makes of a glob, the ends of a class's ranges too, and
    turns a backwards range round: `[C-a]` is `[a-c]`. So no range in these globs ends on a capital.
    Claude Code's Edit tool minds case, so it refuses the chat its own folder spelled in capitals.
    (Corrected 2026-12-30: [it matches in any case](2026-12-30-a-claude-code-chats-deny-rules-do-not-grow-with-its-project.md).)
  - Claude Code hands its sandbox every denied path on one command line, which macOS holds to 1 MiB:
    past it the chat can run no command. So each glob is written once, from
    `/**/dev.purlis.app/read-here/`, for every spelling of the path to it, with a `*` for the project's
    folder, and a folder adds at most 64 KB of rules, however it is named. Only a spool reached through a link is written in full besides, by the name the
    link leads to. A chat whose rules would pass 768 KB with a folder is given none: it keeps no line,
    and its commands run. The deny rules its settings carry for the project and its persona count
    too; a settings file Claude Code reads itself does not. The app logs it with the vaults' lines,
    once for a project, and `purlis doctor` says it.
  - The globs cannot hold every name (none holds a control character), nor the mode, the flags and
    the access list of `read-here` and of the project's folder. The app puts those two folders back
    where it finds them changed, and refuses them only where another user owns them.
  - The reader relies on none of this. What is in the project's folder of the spool and is not named
    as a chat's folder is removed unread, with what it holds, at most 4096 names in one read, after the
    chats' lines were read. The log says so once for the read.
- **Read as the chat's claim.** The app reads the spool as the project opens, each time it hears
  from a chat, and as a chat ends. A line counts only where it checks under the key the host issued
  the chat it names, and under the kept key whose HMAC is the name of the folder it is in. Those
  signatures are the boundary: a line one chat got into another's folder checks under no key of that
  start, and is dropped and counted, as is every line of a start the app kept no key of. The app writes it in its log as what the chat reported,
  never as something it saw. It names only keys the vault holds, at most 64, of a vault the project
  registers. Where listing a vault's names runs its provider's program, as for 1Password, it counts
  the keys and names none, so no file a chat writes has the app run one (#1660).
- **The persona is asked first, for a line heard live and a kept one alike.** The app asks whether
  the chat's persona may use the vault before it reads anything of the vault. Where it may not, the
  line says so and counts the names, and no listing is read. Lines are limited for each project and
  chat, since a chat's number is its project's own.
- **A kept line's persona is the app's own record.** The chat may have ended by the time its line is
  read, so whoever makes a start's folder also writes the persona it starts as, beside the chat's
  spool key in the project's hook spool, which every sandboxed chat is denied. It is never in the
  folder the chat writes, and each start of a chat has its own. The record holds the start's key too,
  so the persona is the one kept for the key that signed the line. A start whose record could not be
  written has no folder. The record goes with the folder.
- **Few log lines, whatever a folder holds.** One read writes one line for each chat and vault, and
  one for each chat whose folder held something else, with the count. Each of those is written at
  most once in ten seconds, and the ones between are counted.
- **A folder lives as long as its chat.** It is removed, with a last read before it, once no run of
  the chat is open, never by its age. A chat started again in its own place keeps its id, so its
  folders stay. A close takes the folders that were there just before it, so one a new start makes
  meanwhile stays; and none while the chat is being started again. A folder is left behind where the app stopped before it heard its chat end. As the
  project next opens, each folder goes whose chat the reopen record does not hold, once nothing was
  made in it for a day, unless a key is still kept for a chat that is not on the record.
- **What is still lost.** A line kept after the chat's last read, or not read before the host drops
  the chat's key, is lost, as a hook line of an ended chat is. So is a line past the bounds. An app
  that hears the line and refuses it has it refused: nothing is kept then. Every other hook line a
  sandboxed chat misses stays lost, as before.
