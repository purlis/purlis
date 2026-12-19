# Amended 2026-12-16: history a forge serves may come from the forge

*Built by G3b (#9364) of the code-to-runners effort (#9337), under its decisions D4 to D6 and
D14.*

A pool's runner may take a clone's **history** from the forge the project's confirmed repository
is on. Everything else of a clone still goes over the link.

1. **§7's rule.** It reads:

   > **Code goes over the link, never over a second connection.**

   It now reads: code goes over the link, and history a forge serves may also be fetched by the
   runner's **host** from that forge, each commit asked for by its exact id, which the desktop has
   proven it holds, into a repository no chat reaches (the quarantine of the amendment of
   2026-12-15). Uncommitted work, and every commit the forge does not serve, goes over the link.
   The reasons of the rule stand: no second path into the runner's bare repos is opened, since
   only the host writes them, and no chat reaches the quarantine.

2. **§7's table, the Code row.** It ends:

   > Saves and pull requests happen on the desktop, so the runner needs no forge credential (FI3)

   An anonymous fetch needs no credential, so FI3 holds as it stood. The runner still has no
   credential of anyone's.

3. **The rejected forge clone.** It reads:

   > A forge-clone mode comes with per-agent identities (SD-7a/b).

   SD-7a/b were closed by ADR 0128's Migration row for #2053, so nothing brings that mode. What
   replaces it is narrower than a clone on the runner: a fetch of named commits, by the host, of
   history alone (D4 to D6).

4. **Amendment of 2026-10-20 (code moves as git bundles), item 5.** It reads:

   > No transport is allowed but the file one

   The file transport alone still enters a project's clone. The host's fetch into the quarantine
   is over `https` alone, follows no redirect, and what reaches the clone from there is a bundle
   the host makes and takes itself.

**Who chooses.** A pool's `codeSource` (`link` by default), and a workspace's
`settings.code.from_forge: false`, which only asks for less. `link` sends no forge fetch. A
repository goes over the link where the pool is on this machine, the runner cannot fetch, the
project has no confirmed repository for it, the host is pinned, the repository is not known to be
public, the runner cannot reach the forge, or the link would carry less.
