# Getting started with GitLab

This page takes you from nothing installed to a chat working in one of your GitLab repos, on
gitlab.com or on a self-managed GitLab. The same steps for GitHub are in
[Getting started with GitHub](github.md).

purlis says **repo** for what GitLab calls a project. In purlis, a **project** is something
else: the git repository where purlis keeps your workspaces, personas, memory and settings.

## What you need

- A Mac with Apple Silicon, or a Linux machine on x86_64. There is no Windows build yet.
- At least one harness, the coding agent a chat runs: Claude Code (`claude`), Codex or
  opencode. Each one signs in with its own login, the first time a chat starts it. With none
  installed, purlis lists each one's official installer once your repo is open, and
  **Install** runs it in a shell.
- GitLab's own command-line tool, [`glab`](https://gitlab.com/gitlab-org/cli), signed in with
  `glab auth login` (add `--hostname <host>` for a self-managed GitLab). purlis lists your
  repos, clones them and opens merge requests through `glab`, as you: it keeps no GitLab token
  of its own.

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

The first window is the welcome, with three doors: **Create a project**, **Get a project from
your forge** and **Open a folder on this machine…**. **Create a project** first asks where it
lives: **GitHub**, **GitLab** or **Only this Mac**.

With **GitLab**, give it a name, pick its owner (you, or a group where you are at least a
Developer), keep it private or make it public, and pick a template for your stack or keep it
empty. **Create project** then makes the project on GitLab with your purlis sign-in, lays it out
in `~/Projects/<name>` (or the place you picked last with **Choose a folder…**), commits it,
pushes that first commit and opens it, with each stage shown as it runs. It needs a purlis
sign-in to GitLab; without one, the page asks you to sign in first and brings you back after.
**Cancel**, or a stage that fails, takes back what it made: the folder, and the project on
GitLab, which GitLab deletes or, where it keeps deleted projects for a while, renames out of the
way at once.

With **Only this Mac**, pick a repo folder on your machine with **Open a repo…**, or type its
path. A clone of a GitLab repo works like any other.

purlis then makes a project for you, on this machine only. Your repo is cloned into a
workspace named after it, and the first chat starts in that clone. Nothing is written into the
repo you picked.

A project that lives only on this machine says so plainly: its tab, and the Project level of
its settings, read **This project lives only on this machine**, with **Publish to GitHub or
GitLab…** beside it. Publish asks what Create asks: pick **GitLab**, keep or change the name
(the folder's), pick the owner, and keep it private or make it public. **Publish** then commits
what is not committed yet, makes the repo on GitLab with your purlis sign-in, pushes the
project's history through purlis's own credential helper, and makes that repo the project's
remote, which its saves push to. Each stage is shown as it runs. **Cancel**, or a stage that
fails, takes back what it made: the repo on GitLab, the remote it named, and the repository
it started when the folder was none. A repo GitLab would not delete is kept, empty: the page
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

**Sign in to GitHub or GitLab**, under the welcome's doors, shows whether `gh` and `glab` are
installed and signed in. Without a purlis sign-in, a GitLab user needs only `glab`. If `glab` is
installed but not signed in, **Sign in to GitLab** runs `glab auth login` in a split beside the pane
you are in, which goes when you're signed in. For a self-managed GitLab, add `--hostname <host>` in
that terminal before you press Enter, because
purlis checks only `gitlab.com`. **Sign in with GitLab** on the same page signs you in to
gitlab.com through your browser: purlis opens gitlab.com there, you approve purlis, and the
browser comes back to purlis by itself. **Sign in with a token…** keeps a GitLab
token, for gitlab.com or a self-managed host, in your system keychain, and the window's GitLab
work then uses it with no `glab` needed: the repo picker, discover, saves and the merge requests
they open, and each workspace's merge request and pipeline. A chat never uses `glab`'s login: it works through your purlis sign-in
([Your forge sign-in](../forges.md)). If `glab` is
signed in to gitlab.com with a personal access token, the page also offers **Use my glab
login**, which copies that token into purlis's own keychain item, never handed to a chat. It
says first what it does. A chat does not use `glab`'s own stored login, with or without that
copy. Nothing is imported unless you press it.

**Get a project from your forge** gets a project a teammate shared as a GitLab repo. Paste
its URL, HTTPS or SSH, and purlis clones it into `~/Projects/<name>`, or into the place you
picked last with **Choose a folder…**. The clone shows its progress, and **Cancel** leaves
nothing behind. purlis then asks whether to trust the project before it opens it, as it does
for every project. A private repo is cloned with your own git sign-in on this machine: your
credential helper for HTTPS, or your SSH key. **Open a folder on this machine…** opens a
project you already have; a folder that is not a project yet is offered to be made one.

Signed in to GitLab in purlis, the same page lists the GitLab repos you are a member of below
the URL box, purlis projects first and marked. Search it by name or group, and press a repo to
get it the same way. Signed in to no forge yet, it says so, with **Sign in…** right there; you
can always paste a URL instead.

## Working with your GitLab repos

The project purlis makes on the first run tracks the forge your repo's `origin` is on, and its
group: a repo cloned from `gitlab.com/my-group/widget` gives a project that tracks GitLab, group
`my-group`. If the repo has no remote, or its remote is on a self-managed GitLab, the first run
asks which forge before it makes the project; pick **GitLab**. To list and clone the repos in
your GitLab group:

1. Open **Project settings…** and, under **Forges**, check that the first forge's **kind** is
   `gitlab` and its **owner** is your group, such as `my-group`. Set **host** to your GitLab's host, such
   as `gitlab.example.com`, or leave it empty for gitlab.com. In `charter.toml` a forge block
   may say `group` instead of `owner`, and `group` wins when it has both.
2. Open **New workspace…**. Its repo picker lists the repos your own `glab` login is a member
   of under that group, asked when the dialog opens; **Refresh** asks again. Pick the ones this
   piece of work needs. A workspace with no repos is fine too.
3. purlis clones each one over HTTPS from its default branch, and sets the clone up to fetch
   and push with `glab auth git-credential`, so git uses your `glab` login.
4. Start a chat in the workspace and choose its harness.

If the picker cannot ask GitLab, it says why in `glab`'s words, for example that `glab` is not
signed in for that host, and tells you the command to run.

From a terminal, `purlis init --forge gitlab --owner <group>` makes a project in the current
directory that tracks that group. Add `--host <host>` for a self-managed GitLab. With
`--adopt <repo>`, `purlis init` reads the forge and group from that repo's `origin` instead,
and without either it asks you to name the forge.

## Saving your project to GitLab

A project is saved with git, as far as its **mode** says, and each mode includes the ones
before it:

| Mode | A save… |
| --- | --- |
| `off` | is never committed |
| `commit` | commits on this machine |
| `push` | also pushes to the project's branch |
| `pr` | pushes to a save branch and opens or updates one merge request |
| `pr-merge` | also sets that merge request to merge when its pipeline succeeds, or merges it once it is ready when there is no pipeline to wait for |

purlis sets that only while a pipeline is running or waiting to run for the merge request.
Until a mode is set, the **Saving** view asks once, before anything is pushed. The project from
the first run has no remote, so only `off` and `commit` have anywhere to go until you push it to
a GitLab repo of its own. The keys are in [the project format](../plane-format.md#chartertoml).

## The five words

purlis has five concepts, and every other word belongs to one of them
([ADR 0072](../adr/0072-charter-has-five-concepts-and-every-other-word-belongs-to-one-of-them.md)):

- **Project:** the git repository that holds your workspaces, personas, memory and settings. A
  code repo is never a project, on any forge.
- **Workspace:** a named piece of work, with its own `workspace.md`, memory, todos and repos.
- **Chat:** one conversation with an agent. It's listed in the sidebar, and you show it in a pane by
  picking it.
- **Persona:** a role a chat can take, with its own instructions, memory and vault.
- **Memory:** what purlis keeps so that the next chat knows what earlier ones learned.
