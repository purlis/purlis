# Amended 2026-12-27 (§5): every name mise reads its config under is held

*For #10543. Amends items 4, 7 and 9 of the amendment of 2026-12-25 on a project's declared tools.
The names, the preset and the two accepted points are the steward's rulings of 2026-12-26 and
2026-12-27, how the floor holds a `mise` folder among them.*

**Why.** Item 9 held a list written from memory. The steward has since read
[mise's documentation](https://mise.jdx.dev/configuration.html). It also says that mise's trust
question is not enough: a file with only plain versions and tasks needs no trust, `mise run`,
`install`, `exec` and `watch` trust the active config by themselves, and `.miserc.toml` loads without
any. So the person's own mise can run a task that a chat planted.

1. **The list is now checked.** `MISE_CONFIGS` holds every name the documentation gives. New in it
   are the whole `mise/` folder, where only its configs were held, and `miserc.toml` in any folder. So
   are `mise-tasks/` and `.mise-tasks/`, which hold tasks as files: `mise run` trusts by itself.
   `mise.*.toml` also covers the systems' own files that mise reads by itself from 2027.6.0
   (`auto_env`). Names only believed to be read stay in it.
2. **No folder brings one into place.** A move is judged by the name it is moved to, so one to
   `mise`, `.mise`, `.config/mise`, `.config/mise.toml` or `.config/miserc.toml` is refused as a write
   there is. A folder moved to `.config` brings what it holds with it. Since `mise`, `mise.toml` and
   `miserc.toml` are held in every folder, a chat cannot fill one with them first. This closes the
   first point under "What this leaves" of item 9, but for item 3 below. A link still can:
   on Linux a chat may write any name where cargo, npm and mise unpack, and link `.config` to a folder
   there, as the amendment of 2026-12-25 says of links. The stand-ins tell mise to read no `.config`; the
   person's own mise would follow it.
3. **At the floor a `mise` folder is held as an entry alone.** A chat there writes everywhere, the
   person's home included, where mise keeps what it installs, its state and its cache in folders
   named `mise`. A person's plain `node` may be mise's, and it writes there each time it runs. So at the
   floor no `mise` folder is made, moved or moved into place, and the configs and tasks in one are held
   by their own names, but the rest of what is in one is written. Two costs:
   - mise's very first run on a machine cannot make its folders from a chat at the floor. The person
     runs it once.
   - Claude Code's own sandbox, on a Mac, holds a name only with everything below it. So there, at the
     floor, a chat can still move a folder holding a `config.toml` to `mise`.
4. **Version files of other tools are left alone** (`.nvmrc`, `.python-version`). They pick a version
   and run no code, and the stand-ins tell mise to read none.
5. **The ceiling stays the folder above the project** (`MISE_CEILING_PATHS`). mise does not search the
   folder a ceiling names, only those below it, as with git's `GIT_CEILING_DIRECTORIES`
   ([`ceiling_paths`](https://mise.jdx.dev/configuration/settings.html)). The project's root itself as
   the ceiling would hide its own `mise.toml`.
6. **`nodejs.org` joins the Package registries**, because mise fetches Node there. Item 7 is
   withdrawn: a first Node install no longer asks.
7. **A mise its owner can write is accepted**, as item 4 has it: no chat can write it through the
   sandbox, and it runs only inside one.
8. **A chat that cannot unpack a package shipping one of these names is the accepted cost.** The
   refusal says so. The person's Notice says why no chat writes the file, that it can't be allowed, and
   that they can run the install in their own terminal. The chat is told the same after the command
   that failed, read from that command's own words, because on Linux those are only "permission
   denied".
9. **A repository that is itself called `mise` is held from a chat that works above it**, and no folder
   below one can be allowed to a chat. A chat that works inside it writes there as anywhere. So the
   check that no chat could have written a file, which a run handed a vault's value rests on, never
   takes a folder called `mise` as its reason. Bringing a project or a clone up to date treats a
   tracked `mise/` as it does the other held names.

mise 2025.10.0 stays the oldest version meant. The documentation read does not confirm it.
