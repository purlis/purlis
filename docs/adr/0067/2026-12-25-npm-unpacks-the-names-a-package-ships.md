# Amended 2026-12-25 (§5, class 5): on Linux, npm unpacks the names a package ships

*For #10344. Extends the amendment of 2026-12-23, which did this for cargo. The author's decision,
for the person to rule on in the pull request.*

## What was wrong

An npm package may ship a `.vscode`, as a crate may. npm writes a package's files in two places: in
its cache's temp folder (`_cacache/tmp`), and in the project's `node_modules`. purlis's wrap on Linux
held the later-code names (`PLANTED`) in both. npm only warns when a file of a package cannot be
written and then ends with success, so the package was left without those files.

## What changes

On Linux, where purlis's own wrap holds the chat:

- **npm's cache in the project's cache home holds none of the names**, as `registry/src` and
  `git/checkouts` of cargo's home do not (`caches::UNPACKED`).
- **A `node_modules`, at any depth of a folder the chat writes, holds none but git's.** What git runs
  from (`.git` and what is in it) stays held there: no npm package brings a repository, and purlis
  runs git itself, outside any sandbox. This is so at the floor too.
- **Nothing is moved across the edge of either, in or out**, by the rule of 2026-12-23: the supervisor
  answers `EXDEV`, so a tool copies and each name it copies is judged. The `node_modules` folder
  itself is inside its edge, so it is not renamed to something else with its packages in it. npm's own
  moves, a package put aside beside the new one, stay inside.
- **A folder held by its name is held whatever is made in it.** `.vscode/node_modules/p/tasks.json`
  is still refused.
- **The name is the kernel's.** A link called `node_modules` that leads to the project frees nothing
  in the project.
- **The look of 2026-11-05 names a link that leads into a `node_modules`**, wherever that one is, from
  anywhere else in the chat's folders, as it does one that leads to where cargo unpacks. A link that
  is itself called `node_modules` and leads to one, an install shared, is not named.
- **A project that lies below a `node_modules` is no package in it**: its own names are held from its
  root down, at the floor and in a wider folder granted at the full sandbox. A project here is the
  chat's own, or one this machine has open or remembers.
- **Such a project's folder is an edge too**, and so is a folder the chat writes that lies below a
  `node_modules`, at either sandbox. Else a folder filled among the packages around it, where the
  names are free, would bring them in when moved. The folders above it are held as entries, so it is
  not moved aside with one of them either.
- **purlis makes no workspace, repo or branch folder named `node_modules`**, since its own checkout
  would be read as packages: not as one is made, and not by renaming a workspace. In any case of its
  letters. One already there is still listed and removed.
- **The folders where the names are free are said once for each folder a chat writes**, in one rule
  whose one pattern holds all the names a package ships, not once in each name's rule. Said for each name, a real chat's
  profile grew past what a start may hand over (`MOST_PROFILE`), so the chat was refused, and every
  rename read the `node_modules` pattern once a name.
- **A declared tool's run trusts no hooks folder or git config a package ships.** Where git's settings
  name one in a `node_modules`, the run is refused on Linux, as for any file a chat may write. One
  in a `node_modules` below a held folder (`.husky/node_modules/x`) is still trusted, unless that
  folder is itself in a `node_modules`: a chat may fill one there under another name, then rename it.
- **Such a run judges links as git reads them**, on every system: each link on the way to git's
  settings, a hooks folder, a hook in one or an included config, and where the last one leads. So a
  hook that links to a script a chat may write (`.git/hooks/pre-commit` to `scripts/pre-commit`) now
  stops a run with a secret, as a hooks folder there already did. The refusal names the hook
  and what it links to, and says to put a copy in place of the link. Ruled on 2026-12-25 in the pull
  request. husky's hooks folder (`.husky/_`) runs the hooks above it, so links there are judged too. A
  hooks folder purlis cannot read is refused.
- **macOS is unchanged**, for the reason given on 2026-12-23: Seatbelt cannot keep a folder from
  being moved out whole.

## Why this is not a way out

A `node_modules` already holds code a chat may write and a person later runs: every package's
scripts, which `npm test` starts. So a name there gives a chat little it did not have. An editor,
direnv and a hook manager read these names in the folder they are opened on, not in the packages
below it. A harness may look further: Claude Code finds skills in folders below its own as it works on
files there, so one started without a sandbox and working inside a package could be offered a skill a
chat wrote in it. That is the same trust as running that package's code. What the names protect, the
project's own settings and those of its branch folders, is held as before.

## What this leaves

- A person who opens a package's folder in an editor opens what a chat could have written.
- `mv node_modules elsewhere` copies, and the copy stops at a package that ships one of the names. A
  program that renames a folder it built elsewhere to `node_modules`, and does not copy when told
  `EXDEV`, stops. npm, pnpm and yarn are not known to do this; no install was run with this change yet.
- A chat resumed from before this change is told once of links into a `node_modules` that were already
  there.
- At the floor npm uses the home's own cache, where the names stay held, so a git dependency npm clones
  there is still refused.
- A folder below a `node_modules` that is no project purlis knows, such as a plain clone put there, is
  read as a package at the floor.
- So is a workspace, repo or branch folder already named `node_modules`, or one given that name by
  a transfer from another machine or without purlis.
- A held name that is itself a link into a `node_modules` (`.vscode`, linked to a settings package's
  own) is written through that link, by what it leads to. A link there before the chat started is
  not named by the Inbox, as nothing there then is; one made or changed after is. A
  declared tool's run with a secret does not trust such a link.
- The look reads nothing in a `node_modules`. A chat in a project below one, granted a folder above
  both, is told of no link in that project.
- A package that ships a `node_modules` below one of the held names (`.claude/skills/s/node_modules`)
  is still left without those files, by the rule that a held folder stays held.
- The other tools' caches still hold the names outside a `node_modules`. Go's module cache unpacks
  what a module ships at its own path, so a module that ships a `.vscode` is still refused there.
