# Amended 2026-12-26: a sign-in file with no usable sign-in in it is signed out

**Ruled by the steward on #10472, and built by it.** It replaces, for Claude Code and Codex alone,
*"Signed in is the harness's own answer, and purlis opens no file to get it"* (§3 as built, #2035).
Items 3 and 4 are *decided in implementation, confirmed by the person on 2026-12-27* (D-10472-6 and
D-10472-7).

**Why.** Claude Code empties its credentials file and leaves it in place once a renewal is refused
(`invalid_grant`). Its status then answers signed out, but a status that fails for a reason of its
own answers the same, so purlis took a file still there as "cannot tell". Every new chat was
started on it, and stopped at once.

1. **Where the status answers signed out and the file is there, purlis reads the file.** It is
   signed out when the file holds no usable sign-in: nothing at all, `{}`, words that are no JSON,
   or JSON whose access and refresh tokens are missing or blank. One of the two is enough to be
   usable, since a harness renews with the other. Beside a usable one it still cannot tell.
2. **Only whether a key is there and blank is learned, never its value.** The value is looked at to
   tell blank from not, and is never kept, compared, written, said or put in an error. Where ADR
   0095 says that purlis *"never reads, copies, stores, vaults or relays"* a subscription's sign-in,
   and where it amends ADR 0087 §5 and ADR 0078 §9 to say so, "reads" now allows this one look; the
   rest stands as it was.
3. **What could not be read is not known to be empty.** A link, a folder, a file purlis may not
   read, or one longer than a megabyte leaves the answer at "cannot tell", so the chat starts.
4. **Codex's own API key in the same file counts as a usable sign-in**, since `codex login` keeps
   one there. opencode has no status that says signed out, so its file is still never opened.
