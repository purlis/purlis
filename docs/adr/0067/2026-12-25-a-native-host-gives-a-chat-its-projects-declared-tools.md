# Amended 2026-12-25 (§5): a native host gives a chat its project's declared tools

*For #10270. The author's decisions in implementation, for the person to rule on in the pull
request.*

**Why.** A Docker pool's image holds a project's toolchain. A native SSH host (#10266) has only what
its owner installed, so a chat there ran the machine's Node, whatever the project's `mise.toml` said.

1. **A stand-in for each declared tool.** At a chat's start purlis reads the tool names in
   `mise.toml`, `.mise.toml` and `.tool-versions`: in the chat's folder, each folder above it up to
   the project's, and the folders right below it (a workspace's clones). For each it writes a short
   shell script, in a folder no chat writes, that is on the chat's `PATH` before the machine's own
   folders. The script asks mise to install what is missing, then runs the command through
   `mise exec`. A Claude Code chat is also pointed at a file that puts that folder first again
   before each command, because the shell's own start files may put a version manager before it.
2. **mise runs only inside the chat's sandbox.** A `mise.toml` is the repository's code. purlis reads
   its tool names and runs nothing of it. The first use installs the tool, so the chat's own proxy
   judges each download, and a host the policy does not allow is refused or asked about as any other.
   Where the chat has a forge route, `github.com` is reached only through that route, so a tool mise
   downloads from GitHub cannot be installed there, whatever the person allows.
   A stand-in that finds it could write its own file is outside the sandbox, and runs the machine's
   own command.
3. **What is installed is the project's**: `mise/` in its cache home, written by its sandboxed chats
   alone, and kept when purlis is updated. As with the package caches (D-1337-6), one chat of a
   project can leave there code that a later one runs. The later-code names are let through in
   `mise/data` and `mise/cache`, as they are where cargo unpacks crates, because a tool's archive may
   ship them and mise clones some tools' builders into its cache.
4. **Only the machine's own mise**, found on its `PATH`: outside every folder the chat writes, and
   writable by nobody but root or the account itself. The compile cache asks that the owner cannot
   write its program either; this does not, because mise's own installer leaves it so, and it runs
   only inside the sandbox.
5. **Some names never get a stand-in**: purlis's own, shells, `env`, `sudo`, git, ssh and the forges'
   programs. purlis's hooks and its forge route rest on those, and a repository must not choose them.
   Rust gets none either: mise installs it in cargo's own `bin`, which no chat writes, and the
   machine's rustup reads `rust-toolchain.toml` itself.
6. **Where the tools cannot be had, the chat is told and uses the machine's own**: no mise there
   (#10402 will install one), the basic sandbox (which has no cache home on Linux, #10320), or
   Package registries off. The stand-in says which, once in a chat. An install that fails is said
   each time, so a chat never gets another version than the declared one unsaid.
7. **No preset is widened.** `nodejs.org` is not among the package registries, so the first Node
   install asks the person.
8. **Two programs never run on a declared tool.** The harness itself keeps the machine's own: one
   installed through npm is a Node script, and the project's Node is not chosen for it. And a run
   that is handed a vault's value (D-PE-ruling-2) takes no program from the stand-ins, because they
   run what the project's files say, and a chat writes those.

A container's runner is unchanged: only a host whose chats run in systemd units of their own does
this.
