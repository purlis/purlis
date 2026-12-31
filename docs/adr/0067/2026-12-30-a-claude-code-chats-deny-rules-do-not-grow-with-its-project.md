# Amended 2026-12-30 (§5): a Claude Code chat's deny rules do not grow with its project

*For #11065. The author's decisions in implementation, for the person to rule on in the pull
request.*

**Why.** Claude Code's auto mode checks no action of a chat whose permission rules pass about 1 MB in
all, and asks the person about every one. purlis wrote each held path up to four times for the Read
and Edit tools: itself, what is below it, and both again with a class for each letter's two cases. It
wrote them for every workspace's manifest and every clone. One project's chats had 4,443 rules.

1. **The tools have one rule for a path.** A rule on a path holds what is below it, and Claude Code
   matches it in any case. So the `/**` rule beside each, and its copy in both cases, are gone from
   `permissions.deny`. Measured on 2.1.358 on Linux, for Read, Edit and Write, and for Grep and Glob,
   which answer to the Read rules: each refuses a search in a held folder, in any case, and leaves what
   is held out of one that starts above it. A test has the real Claude Code answer for the version
   purlis supports, on Linux and on macOS. This replaces what the
   amendment of 2026-12-22 says of the Edit tool, that it minds case.
2. **What every workspace has is held by one glob** in the project's own `workspaces` folder: a workspace's
   manifest, a branch folder's `.git`, a clone's git `config` and its submodules'.
3. **A rule another one holds is left out**: one on a path below another's, or on a path a glob
   matches. The `ignore` crate reads the globs, by gitignore's rules, as Claude Code does. Only a rule on
   a whole path is left out, and only a glob of `*` alone is counted on.
4. **The sandbox's own lists are unchanged.** `denyRead` and `denyWrite` name every path still, in both
   cases, since macOS compares a path as it is spelled there and Claude Code pins only the folders above
   a plain path. So what holds a chat's commands is what held them before.
5. **A test bounds the rules** at 128 KB (`MOST_DENY_TEXT`) in a project of 60 workspaces, 180 clones and
   540 branch folders, at both levels, with a read-here folder's rules among them. It requires as many
   rules as a project of two workspaces has, leaving out of the count the rules on submodules' `.git`
   files, which do grow with the project (see below). Another asks, for every path the sandbox denies,
   that the tools are kept from it too.

**What this leaves.** A path that is one of a kind has a rule of its own still: a program a repository's
config names outside the held folders, a vault kept outside the project, a submodule's `.git` file, and,
at the full sandbox, a clone in a folder chats may be granted. Each name a path has across a macOS
firmlink is written too, as Claude Code is not known to read the two as one.
