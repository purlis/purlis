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
  chat's prompt key, the one secret of a chat that whoever composes its start holds. The ruling
  asked for the chat's token, but the host issues that only after a window has composed the start.
  The token still signs each line. One function makes the folder, for a start the window composes and
  one the session host composes alike, before the chat runs, and the start names the folder to the
  chat in `PURLIS_READ_HERE_DIR`. A chat has no folder, and keeps nothing, where its hooks do not
  report on the project's own socket, on a pool's runner, and on Windows.
- **Names only, never a value.** A line holds the chat's number, the vault, and the keys the
  `secret exec` read, taken from the vault's own answers once it has read them. A read that fails or
  is stopped keeps a line that names no key, since what was typed for one may be a value. No
  vault's program is run to write the line. A line is signed with the chat's spool key over a label
  of its own, so it is never taken for a hook line or a queued message.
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
    names in it and in the project's folder, and no other entry changes. The chat's folder, and each
    one above it, cannot be moved. Inside its own folder the chat may write anything, folders and
    links included. Reads stay denied but for the chat's own folder, and the Read and Edit tools are
    denied all of it.
  - The reader relies on none of this. Anything in the project's folder of the spool that is not
    named as a chat's folder is removed unread.
- **Read as the chat's claim.** The app reads the spool as the project opens, each time it hears
  from a chat, and as a chat ends. A line is taken only where it checks under the key the host
  issued the chat it names: that signature is the boundary, and the folder a line is in says only
  which start of a chat could write there. The app writes it in its log as what the chat reported,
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
  folder the chat writes, and each start of a chat has its own. Where there is no such record, or it
  does not read, the persona is not known, and the line is written as for one that may not use the
  vault. The record goes with the folder.
- **Few log lines, whatever a folder holds.** One read writes one line for each chat and vault, and
  one for each chat whose folder held something else, with the count. Each of those is written at
  most once in ten seconds, and the ones between are counted.
- **A folder lives as long as its chat.** It is removed, with a last read before it, once no run of
  the chat is open, never by its age. A chat started again in its own place keeps its id, so its
  folders stay. A folder stays behind where the app stopped before it heard its chat end.
- **What is still lost.** A line kept after the chat's last read, or not read before the host drops
  the chat's key, is lost, as a hook line of an ended chat is. So is a line past the bounds. An app
  that hears the line and refuses it has it refused: nothing is kept then. Every other hook line a
  sandboxed chat misses stays lost, as before.
