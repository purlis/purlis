# Getting started with GitHub

This page takes you from nothing installed to a chat working in one of your GitHub repos. The
same steps for GitLab are in [Getting started with GitLab](gitlab.md).

## What you need

- A Mac with Apple Silicon, or a Linux machine on x86_64. There is no Windows build yet.
- At least one harness, the coding agent a chat runs: Claude Code (`claude`), Codex or
  opencode. Each one signs in with its own login, the first time a chat starts it. With none
  installed, purlis lists each one's official installer once your repo is open, and
  **Install** runs it in a shell.
- GitHub's own command-line tool, [`gh`](https://cli.github.com/), signed in with
  `gh auth login`. purlis lists your repos, clones them and opens pull requests through `gh`,
  as you: it keeps no GitHub token of its own.

## Install

The quickest way is from a terminal. It installs the latest stable release for your machine,
and on macOS it avoids the first-launch refusal described below
([`install.sh`](../../install.sh) says what it does):

```sh
curl -fsSL https://raw.githubusercontent.com/purlis/purlis/main/install.sh | sh
```

Or download the newest release from the
[releases page](https://github.com/purlis/purlis/releases/latest):

- **macOS:** `purlis-macos-arm64.dmg`. Open it and drag **purlis** to Applications. The build
  is not notarized, so macOS refuses the first launch from a download. Run this once, before
  the first launch:

  ```sh
  xattr -dr com.apple.quarantine /Applications/purlis.app
  ```

  To use the `purlis` command in a terminal, run **Install `purlis` command in PATH** from the
  command palette.
- **Linux:** `purlis-linux-x86_64.deb` (`sudo apt install ./purlis-linux-x86_64.deb`, which also
  puts `purlis` on your `PATH`), or the AppImage, `purlis-linux-x86_64-appimage.AppImage`.

After that, purlis updates itself: it checks the release's signature before it installs
anything, and it asks before it installs. A `.deb` install is updated by installing the next
`.deb`. [How purlis updates itself](../updating.md) has the details.

## The first run

The first window is the welcome. It offers three doors: **Create a project**, **Get a project
from your forge** and **Open a folder on this machine…**, with **Sign in to GitHub or GitLab**
under them and your recent projects below. It looks the same whatever your machine
remembers.

**Create a project** first asks where it lives: **GitHub**, **GitLab** or **Only this Mac**.

With **GitHub**, give it a name, pick its owner (you, or an organisation you belong to), keep it
private or make it public, and pick a template for your stack or keep it empty. **Create
project** then makes the repo on GitHub with your purlis sign-in, lays out the project in
`~/Projects/<name>` (or the place you picked last with **Choose a folder…**), commits it, pushes
that first commit and opens the project, with each stage shown as it runs. It needs a purlis
sign-in to GitHub; without one, the page asks you to sign in first and brings you back after.
**Cancel**, or a stage that fails, takes back what it made: the folder, and the repo on GitHub.
GitHub lets a token delete a repo only with the `delete_repo` scope, which purlis does not ask
for, so a push that fails after the repo was made can leave that empty repo; purlis then names
it and the settings page where you delete it.

With **Only this Mac**, pick a repo folder on your machine with **Open a repo…**, or
type its path. purlis then makes a project for you. A project is a git repository where purlis
keeps your workspaces, personas, memory and settings, and this first one lives on this machine
only. Your repo is cloned into a workspace named after it, and the first chat starts in that
clone. Nothing is written into the repo you picked.

A project that lives only on this machine says so plainly: its tab, and the Project level of
its settings, read **This project lives only on this machine**, with **Publish to GitHub or
GitLab…** beside it. Publish asks what Create asks: pick **GitHub**, keep or change the name
(the folder's), pick the owner, and keep it private or make it public. **Publish** then commits
what is not committed yet, makes the repo on GitHub with your purlis sign-in, pushes the
project's history through purlis's own credential helper, and makes that repo the project's
remote, which its saves push to. Each stage is shown as it runs. **Cancel**, or a stage that
fails, takes back what it made: the repo on GitHub, the remote it named, and the repository
it started when the folder was none. A repo GitHub would not delete is kept, empty: the page
says so with a link to its settings, and **Retry** pushes into it. Once published, the line is
gone.

No chat can write the repository Publish makes: every sandboxed chat is kept from the project's
`.git`, whether or not it was there when the chat started. A chat kept running from before the
window opened (one an earlier purlis may have started) refuses Publish, which names it: restart
it or end it, then **Retry**. One limit purlis does not look for: a program a chat started and
left running keeps the sandbox it started in, and restarting purlis does not end it: it no
longer belongs to its chat, and purlis keeps chat programs running across its own restart. If a
chat may have left something running, end it yourself, or log out or restart the computer,
before you publish.

Under **On this machine**, the page shows which harnesses it found and whether each is signed
in.

**Sign in to GitHub or GitLab** offers **Sign in with GitHub**. purlis shows a short code and
a button that opens GitHub's own page in your browser; enter the code there, approve purlis,
and you come back signed in to github.com. GitHub asks you to let purlis reach your repositories
(`repo`) and the names of your organisations (`read:org`). purlis keeps the sign-in in your
system keychain, renews it before it expires, and never hands it to a chat. If GitHub ends it,
a notice names the account and offers **Sign in again**. Beside it, **Sign in with a token…**
keeps a GitHub token in your system keychain instead, and is the way on a GitHub Enterprise
server. The window's GitHub work then uses your sign-in, with no `gh` needed: the repo
picker, discover, saves and the pull requests they open, and each workspace's pull request and
checks. The page also shows whether `gh` and `glab` are installed and signed in: a host you
have not signed in to through purlis still uses `gh` for the window's own work. A chat never uses
`gh`'s login: it works through your purlis sign-in ([Your forge sign-in](../forges.md)). If `gh` is
installed but not signed in, **Sign in to GitHub** runs `gh auth login` in a split beside the pane
you are in, which goes when you're signed in.
If `gh` is already signed in to github.com, the page also offers **Use my gh login**. It says
first what it does: the token `gh` keeps is copied into purlis's own keychain item, which purlis
never hands to a chat. A chat does not use `gh`'s own stored login, with or without that copy.
Nothing is imported unless you press it.

**Get a project from your forge** gets a teammate's project. Paste its URL, HTTPS or SSH, and
purlis clones it into `~/Projects/<name>`, or into the place you picked last with **Choose a
folder…**. The clone shows its progress, and **Cancel** leaves nothing behind. purlis then asks
whether to trust the project before it opens it, as it does for every project. A private repo
is cloned with your own git sign-in on this machine: your credential helper for HTTPS (`gh`
sets one up with `gh auth setup-git`), or your SSH key.

Signed in to GitHub in purlis, the same page lists your repos and your organisations' repos
below the URL box, purlis projects first and marked. Search it by name or owner, and press a
repo to get it the same way. Signed in to no forge yet, it says so, with **Sign in…** right
there; you can always paste a URL instead.

## Working with your GitHub repos

The project purlis makes on the first run tracks the forge your repo's `origin` is on, and its
owner: a repo cloned from `github.com/acme/widget` gives a project that tracks GitHub, owner
`acme`. If the repo has no remote, or its remote is not on github.com or gitlab.com, the first
run asks which forge before it makes the project. To list and clone the repos under your account
or organisation:

1. Open **Project settings…** and, under **Forges**, check the first forge's **owner**: your
   GitHub user or organisation. Leave **host** empty for github.com, or set it to your GitHub
   Enterprise Server's host, such as `github.example.com`.
2. Open **New workspace…**. Its repo picker lists the repos your own `gh` login reaches under
   that owner, asked when the dialog opens; **Refresh** asks again. Pick the ones this piece of
   work needs. A workspace with no repos is fine too.
3. purlis clones each one over HTTPS from its default branch, and sets the clone up to fetch
   and push with `gh auth git-credential`, so git uses your `gh` login.
4. Start a chat in the workspace and choose its harness.

If the picker cannot ask GitHub, it says why in `gh`'s words, for example that `gh` is not
signed in for that host, and tells you the command to run.

From a terminal, `purlis init --forge github --owner <owner>` makes a project in the current
directory that tracks that owner. Add `--host <host>` for GitHub Enterprise Server. With
`--adopt <repo>`, `purlis init` reads the forge and owner from that repo's `origin` instead, and
without either it asks you to name the forge.

## Saving your project to GitHub

A project is saved with git, as far as its **mode** says, and each mode includes the ones
before it:

| Mode | A save… |
| --- | --- |
| `off` | is never committed |
| `commit` | commits on this machine |
| `push` | also pushes to the project's branch |
| `pr` | pushes to a save branch and opens or updates one pull request |
| `pr-merge` | also merges that pull request itself, once every check on the pushed commit has passed. It never merges past a failed check, required or not, and never before its checks could have started; a red pull request stays open, and your next save goes onto it. The Saving view and the Inbox then offer **Fix in a chat** and **Merge as it stands…** |

Until a mode is set, the **Saving** view asks once, before anything is pushed. The project from
the first run has no remote, so only `off` and `commit` have anywhere to go until you push it to
a GitHub repository of its own. The keys are in [the project format](../plane-format.md#chartertoml).

## The five words

purlis has five concepts, and every other word belongs to one of them
([ADR 0072](../adr/0072-charter-has-five-concepts-and-every-other-word-belongs-to-one-of-them.md)):

- **Project:** the git repository that holds your workspaces, personas, memory and settings. A
  code repo is never a project.
- **Workspace:** a named piece of work, with its own `workspace.md`, memory, todos and repos.
- **Chat:** one conversation with an agent. It's listed in the sidebar, and you show it in a pane by
  picking it.
- **Persona:** a role a chat can take, with its own instructions, memory and vault.
- **Memory:** what purlis keeps so that the next chat knows what earlier ones learned.
