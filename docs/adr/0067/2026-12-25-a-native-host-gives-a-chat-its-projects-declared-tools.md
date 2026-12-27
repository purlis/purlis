# Amended 2026-12-25 (§5): a native host gives a chat its project's declared tools

*For #10270. The author's decisions in implementation, for the person to rule on in the pull
request, except the split in item 3 and the names held in item 9, which the steward ruled on
2026-12-25 and 2026-12-26.*

**Why.** A Docker pool's image holds a project's toolchain. A native SSH host (#10266) has only what
its owner installed, so a chat there ran the machine's Node, whatever the project's `mise.toml` said.

1. **A stand-in for each declared tool.** At a chat's start purlis reads the tool names in
   `mise.toml`, `.mise.toml`, `mise.local.toml` and `.tool-versions`: in the chat's folder, each
   folder above it up to the project's, and the folders right below it (a workspace's clones). For
   each it writes a short shell script, in a folder no chat writes, that is on the chat's `PATH`
   before the machine's own folders. A Claude Code chat is also pointed at a file that puts that
   folder first again before each command, because the shell's own start files may put a version
   manager before it.
   Run in a folder that declares its tool, or below one, the script asks mise to install that one
   tool where it is missing, then runs the program mise names, through `mise exec` with mise's own
   installing off. So a declared tool that cannot be had takes none of the others with it. Run
   anywhere else, it is the machine's own command and mise is not asked. The folder is judged by its
   real path, so a link to a folder outside the project declares nothing.
   The stand-ins stay on the `PATH`, before what `mise exec` adds to it, so a declared tool that a
   command starts by name, or that an install needs (npm, for an `npm:` tool), is had the same way,
   and one started in another clone is that clone's.
   The variables that point mise at purlis's folders are set in the stand-in alone. A program the
   project does not declare may be a stand-in of the machine's own mise, which would find none of
   the person's tools in purlis's folders. One run through `mise exec` in the chat does see them, and
   `mise exec` is refused outside the project (item 9).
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
   share what they install, as chats share a package cache (D-1337-6). The cost is a download, and
   the disk, for each persona that uses a tool.
   An install uses package caches of the persona's own as well, in `cache/installs/`: the project's
   shared ones (cargo's sources, Go's modules, pnpm's store) are written by every persona and built
   from without a check.
   No chat writes the stand-ins. The harness has them on its `PATH`, and on a Mac it runs outside
   its sandbox, so a chat in the basic sandbox is now kept from writing any project's cache home on
   a Mac too, as it was on Linux (amended 2026-12-23).
   The later-code names are let through in `data` and `cache`, as they are where cargo unpacks
   crates, because a tool's archive may ship them and mise clones some tools' builders into its
   cache. The look at a turn's end knows a link in the project that leads into any persona's `mise/`,
   as it knows one into cargo's folders (amended 2026-12-23). **Only the desktop app takes that look,
   for the chats it runs itself.** No chat on a runner or a native host is looked at (#10542), so there
   neither such a link nor any other name that arrives is told.
4. **Only the machine's own mise**, found on its `PATH`: outside every folder the chat writes, owned
   by root or by the account itself, with neither it nor its folder writable by anyone else. The compile cache asks that the
   owner cannot write its program either; this does not, because mise's own installer leaves it so,
   and it runs only inside the sandbox.
5. **Some names never get a stand-in**: purlis's own, shells, `env`, `sudo`, git, ssh and the forges'
   programs. purlis's hooks and its forge route rest on those, and a repository must not choose them.
   Rust gets none either: mise installs it in cargo's own `bin`, which no chat writes, and the
   machine's rustup reads `rust-toolchain.toml` itself.
6. **Where the tools cannot be had, the chat is told and uses the machine's own**: no mise there
   (#10402 will install one), the basic sandbox (which has no cache home, #10320), Package
   registries off, or a host that is a Mac, where purlis runs no mise (#10544). The stand-in says which,
   once in a chat. A tool that cannot be installed is said each time its command is run.
   **This holds only for a command with a stand-in, in a folder purlis read as declaring its tool.**
   The machine's own runs unsaid:
   - for a command purlis does not know a tool has: `npm:typescript` gets a stand-in named
     `typescript`, and none for `tsc`. `mise exec -- tsc` reaches it;
   - for a tool declared after the chat started, or declared only in a folder purlis did not read, or
     only in `.config/mise/`;
   - for a command a tool's own install runs, so that an install never waits on itself;
   - where a Codex or opencode chat runs a command through a login shell whose start files put a
     version manager first: only Claude Code reads a file before each command;
   - for what the machine's own runs in turn, where that is a version manager's stand-in (in a
     folder `shims`): it is given a `PATH` without purlis's, or the two could run each other forever;
   - for a chat still running with stand-ins that no chat has started with for a month, which a later
     start takes away.
7. **No preset is widened.** `nodejs.org` is not among the package registries, so the first Node
   install asks the person.
8. **Two programs never run on a declared tool.** The harness itself keeps the machine's own: one
   installed through npm is a Node script, and the project's Node is not chosen for it. And a run
   that is handed a vault's value (D-PE-ruling-2) takes no program from the stand-ins, because they
   run what the project's files say.
9. **What declares the tools is not a chat's to write.** Every name mise reads its config under joins
   the later-code names (`PLANTED`), from one list, `MISE_CONFIGS`: `mise.toml` and `.mise.toml` with
   their `.local` and environment's forms (`mise.*.toml`), `.mise/`, `mise/config.toml` and its forms,
   `mise/conf.d/`, `.config/mise/`, `.config/mise.toml` and its forms, `.miserc.toml`, `.rtx.toml` and
   `.tool-versions` (the steward's rulings of 2026-12-26, #10270 and #10543). They are held at any
   depth in every folder a chat writes, in every sandboxed chat on every machine. A name left out is
   a way round the split of item 3: a chat of a narrow persona could write a file that a wider
   persona's plain `node` then reads, and that file can name a program to download and code to run.
   **The list is from memory, not from mise's documentation**, which the chats that wrote and
   reviewed this could not read. It holds names that are only believed to be read, and is to be
   checked against the documentation.
   They are held in a `node_modules` too, unlike the other names a package may ship (amended
   2026-12-25, npm): mise reads each file it finds going up from where a command is run.
   A native host's chats tell mise to read only the four of item 1
   (`MISE_OVERRIDE_CONFIG_FILENAMES`, `MISE_OVERRIDE_TOOL_VERSIONS_FILENAMES`), no environment's own
   (`MISE_ENV` empty) nor the system's (`MISE_AUTO_ENV=0`), no other tool's version file such as `.nvmrc`
   (`MISE_IDIOMATIC_VERSION_FILE_ENABLE_TOOLS` empty, and the older switches off), and no lock file
   (`MISE_LOCKFILE=0`), which says where a tool is downloaded from and which a chat may write. So a
   version a project pins only in `mise.lock` is not kept to: pin it in `mise.toml`. `.config/mise/`
   is held but not read there: a chat cannot write in it, but it can move a folder that holds a
   `mise` to `.config`.
   **mise 2025.10.0 is the oldest these are meant for**, believed to be the first that reads no other
   tool's version file unless told to. That is not checked against its documentation either, and
   purlis does not check the version there.
   mise follows a declaring file that is a link, to a file of a name no rule holds. So where one is,
   in the folder a command is run in or above it in the project, the stand-in says so and does not
   ask mise.
   In a `node_modules`, where a package a person unpacked may have brought a `mise.toml`, mise is
   asked in the folder above, and the program starts where the command was run. purlis reads no tool
   from there.
   `mise` itself is run only in the project, by the folder's real path, and in no `node_modules`: a
   chat may write a `mise.toml` where its own tools are unpacked, and put a link to that folder in
   place of one of the project's. Nor does it take another folder to go to: `-C` and `--cd` before a `--`
   are refused in every spelling, and `MISE_CD` is unset in every stand-in. mise's questions, such as
   whether to trust a file, are answered yes
   (`MISE_YES`) for an install alone.

   **What this leaves.**
   - A chat may move a folder it filled under another name to `mise` or `.config`, past the names of
     more than one part. The person's own mise, outside any sandbox, may read what is there; the
     stand-ins tell mise not to.
   - An install reads the project's own files, such as an `.npmrc` that names a registry. A chat may
     write those, as it may a `package.json`.
   - What a declaring file names is not held. One that sources a script of the project's runs what a
     chat may have written there, as a `package.json` script does.
   - A package that ships one of these names is not unpacked in a chat's folder, a `node_modules`
     included, so an npm install that brings one fails there; nor, on Linux, in a
     cache other than cargo's, npm's and mise's own. On macOS a Codex or opencode chat cannot unpack a crate
     that ships one, as with `.vscode` (amended 2026-12-23): the `snow` crate ships a `mise.toml`.

Items 1 to 8 are for a native host alone: one whose chats run in systemd units of their own, or a Mac
its service manager started purlis on, where the chat is told and nothing is installed. A container's
runner is unchanged by them.
