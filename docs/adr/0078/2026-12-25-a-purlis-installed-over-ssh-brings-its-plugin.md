# Amended 2026-12-25: a purlis installed over SSH brings its plugin, and a link reads the kernel again

**Built by #10416 and #10424.** It amends §5 (the install), the amendment of 2026-12-24 on older
kernels (its *Left for later*) and the one of 2026-11-15 on what the install's check protects. The
items are *decided in implementation, confirmed by the person on 2026-12-27* (D-10416-1 to
D-10416-5), but for D-10496-1, which is *decided in implementation, to be confirmed*.

**Why.** A host arms each chat with the plugin beside its binary and refuses a sandboxed Claude
Code chat without one. A package and the runner image bring that plugin. The install over SSH put
one file there, the binary, so a native SSH host refused every Claude Code chat.

1. **The plugin is compiled into the `purlis` binary** (D-10416-1). The plugin is code that every
   chat runs, so it has to be verified as the binary is. Inside the binary it is: the release's
   signature and the digest the machine compares cover both, and a version can't be installed with
   another version's plugin. The alternative was a second signed asset with its own download,
   digest and unpacking there. It would have given the same guarantee with more that can go wrong,
   and a binary and a plugin that could differ. The cost is about 400 KB in the binary.
2. **The placed binary writes it to `<config>/server/<version>/plugin`** (D-10416-2), with
   `purlis bridge --place-plugin`, run only after the binary was found to be the one verified. It is
   made under a temporary name, read back, then renamed. Installs of one version at once take turns. An install that finds the version there
   already checks the plugin too, and replaces it whole where it is not exactly the binary's own: a
   file changed, added or missing, a link, or anything another user owns or may write. A version is
   armed from that folder alone: beside a package's binary purlis also looks in the package's
   folders, which here would be folders nothing checks.
   The turns are by a lock on `<version>/plugin.lock` (#10496, D-10496-1), a file and not the
   version's folder, which can't be opened for writing as a lock on a network drive can need.
   On a drive with no locks an install goes on without one: each makes its own copy and renames
   it into place.
3. **A version whose plugin can't be put there is refused** (D-10416-3), as one whose binary can't
   be. The next try starts from what is there. Drained versions are removed before it is placed,
   since a full disk may need their room.
4. **The machine's Landlock version is read again as each link to it is made**, where its host was
   told an older one (D-10416-4). A kernel is changed by a restart, and no link outlives that, so the
   link after it finds the new kernel. It is one more SSH command beside the link, which never waits
   for it. What the host was told is kept apart from what was read last, and the pool says the
   second. The host goes on taking the first until purlis is updated there, so it is read again
   even once the kernel has every rule: a machine that starts its older kernel again has the pool
   say so. A read that fails is kept as not known, and the pool says that it could not read the
   kernel, unless it says what the host was told already, which is the least a chat there has. A
   host told of no older kernel is not asked. The session protocol is unchanged.
5. **`purlis plugin install` is refused from such a version** (D-10416-5). It would have the
   person's own Claude Code run hooks that name this version's binary, which goes once later
   versions have taken its place, and Claude Code lets a tool call through where a hook's program
   is missing. The same holds for everything that writes those hooks: `purlis migrate`, `purlis
   doctor --fix` and the app's own refresh. Claude Code's could not be installed there before, since
   no plugin was found to copy. Codex's and opencode's need none, so hooks they were given before
   this may name a version that is removed later. `purlis doctor` says so once it is.

**It goes with its version.** An update puts the new version's plugin beside the new binary, the
old version's chats keep theirs, and a drained version is pruned with its whole folder.

**What this doesn't protect against** is what the 2026-11-15 amendment says of the binary: the
machine's own account can change either file once it is placed. A sandboxed chat can't: it reads
`<config>/server` and never writes there.
