# Amended 2026-12-25 (§5): a native host gives a chat its project's declared tools

*For #10270. The author's decisions in implementation, for the person to rule on in the pull
request, but items 3 and 9, which are the steward's rulings of 2026-12-25 and 2026-12-26.*

**Why.** A Docker pool's image holds a project's toolchain. A native SSH host (#10266) has only what
its owner installed, so a chat there ran the machine's Node, whatever the project's `mise.toml` said.

1. **A stand-in for each declared tool.** At a chat's start purlis reads the tool names in
   `mise.toml`, `.mise.toml`, `mise.local.toml`, `.config/mise/config.toml` and `.tool-versions`: in the chat's folder, each folder above it up to
   the project's, and the folders right below it (a workspace's clones). For each it writes a short
   shell script, in a folder no chat writes, that is on the chat's `PATH` before the machine's own
   folders. The script asks mise to install the one tool it stands in for, where the folder it is
   run in declares it and it is missing, then runs the command through `mise exec` with mise's own
   installing off. So a declared tool that cannot be had takes none of the others with it. A Claude Code chat is also pointed at a file that puts that folder first again
   before each command, because the shell's own start files may put a version manager before it.
2. **mise runs only inside the chat's sandbox.** A `mise.toml` is the repository's code. purlis reads
   its tool names and runs nothing of it. The first use installs the tool, so the chat's own proxy
   judges each download, and a host the policy does not allow is refused or asked about as any other.
   Where the chat has a forge route, `github.com` is reached only through that route, so a tool mise
   downloads from GitHub cannot be installed there, whatever the person allows.
   A stand-in that finds it could write its own file is outside the sandbox, and runs the machine's
   own command.
3. **What is installed is one persona's, at one level, in the project's cache home**:
   `mise/<level>/<persona>/`, with `data`, `cache` and `state` in it, split as the compile cache is
   and kept when purlis is updated. An installed tool is code a later chat runs, so a chat of a
   narrow persona never writes one that a chat of a wider persona runs. The persona is the one whose
   grants the chat's sandbox was compiled with. Its folder is all the chat writes: purlis makes the
   folders above it, and takes out a link put in place of one. Chats of one persona and level still
   share what they install, as chats share a package cache (D-1337-6). The cost is a download and the
   disk for each persona that uses a tool.
   The later-code names are let through in `data` and `cache`, as they are where cargo unpacks
   crates, because a tool's archive may ship them and mise clones some tools' builders into its
   cache. A link in the project that leads into any persona's `mise/` is told at the end of the turn,
   as one into cargo's folders is (amended 2026-12-23).
4. **Only the machine's own mise**, found on its `PATH`: outside every folder the chat writes, and
   owned by root or the account itself and writable by nobody else. The compile cache asks that the owner cannot
   write its program either; this does not, because mise's own installer leaves it so, and it runs
   only inside the sandbox.
5. **Some names never get a stand-in**: purlis's own, shells, `env`, `sudo`, git, ssh and the forges'
   programs. purlis's hooks and its forge route rest on those, and a repository must not choose them.
   Rust gets none either: mise installs it in cargo's own `bin`, which no chat writes, and the
   machine's rustup reads `rust-toolchain.toml` itself.
6. **Where the tools cannot be had, the chat is told and uses the machine's own**: no mise there
   (#10402 will install one), the basic sandbox (which has no cache home on Linux, #10320), or
   Package registries off, or a host that is a Mac, where purlis runs no mise yet. The stand-in says
   which, once in a chat. A tool that cannot be installed is said each time its command is run.
   **This holds for the commands that have a stand-in, and no others.** The machine's own runs
   unsaid:
   - for a command purlis does not know a tool has: `npm:typescript` gets a stand-in named
     `typescript`, and none for `tsc`. `mise exec -- tsc` reaches it;
   - for a tool declared after the chat started, until the chat is started again;
   - for a chat still running with stand-ins no chat has started with for a month, which a later
     start takes away.
7. **No preset is widened.** `nodejs.org` is not among the package registries, so the first Node
   install asks the person.
8. **Two programs never run on a declared tool.** The harness itself keeps the machine's own: one
   installed through npm is a Node script, and the project's Node is not chosen for it. And a run
   that is handed a vault's value (D-PE-ruling-2) takes no program from the stand-ins, because they
   run what the project's files say, and a chat writes those.

9. **What declares the tools is no chat's to write.** `mise.toml`, `.mise.toml`, `mise.local.toml`,
   `.config/mise/` and `.tool-versions` join the later-code names (`PLANTED`), held as `.envrc` is:
   at any depth in every folder a chat writes, in every sandboxed chat on every machine. A split
   folder alone does not keep personas apart: a chat of a narrow persona could write a `mise.toml`
   that a wider persona's plain `node` then reads, and it can name a program to download and code to
   run. A chat proposes such a change as it does any later-code file's.
   mise knows its config by more names than these, so it is told to read these alone
   (`MISE_OVERRIDE_CONFIG_FILENAMES`, `MISE_OVERRIDE_TOOL_VERSIONS_FILENAMES`), and no lock file
   (`MISE_LOCKFILE=0`), which says where a tool is downloaded from and which a chat may write. So a
   version a project pins only in `mise.lock` is not kept to: pin it in `mise.toml`.
   The cost is the one those names have already: on Linux, a package that ships one of them is not
   unpacked in a chat's folder, or in a cache other than cargo's and mise's own.

A container's runner is unchanged by items 1 to 8: only a host whose chats run in systemd units of their own does
this.
