# Settings is shown over the window, never as a tab

Status: **accepted** (2026-12-19) by the operator. Spec #9987, ticket #9995. It amends
[ADR 0038](0038-the-window-is-four-regions-and-what-has-no-region-is-named.md)
([amendment of 2026-12-19](0038/2026-12-19-settings-covers-every-region-but-the-title-bar.md)),
and it leans on [ADR 0033](0033-a-plane-is-a-project-and-a-window-may-hold-several.md) (one
window holds a project) and on [ADR 0054](0054-projects-live-in-the-title-bar-and-the-workspace-strip-draws-pins.md)
as superseded in part by its amendments of
[2026-10-23](0054/2026-10-23-the-projects-move-to-the-rail-and-the-strip-goes.md) (the projects
are on the project rail) and
[2026-10-24](0054/2026-10-24-the-workspaces-move-to-the-title-bar.md) (the pinned workspaces are
chips in the title bar). Nothing here changes code; the build is #9987's tickets.

## Where purlis is today

- **Settings is a view tab, kept per project.** It is one view with a level switcher (You,
  Project, Workspace), and it opens as a tab in the project in front. So the You page, which
  is this machine's and holds for every project, exists once in every project, and Workspace
  pages sit in the work strips beside chats, terminals and files.
- **You can't tell what a change applies to.** When the same page is open as tabs in two
  workspaces or two projects, the copies look like separate things. Settings tabs also crowd
  the work tabs, come back at launch, get pinned and get torn off into tab windows as if they
  were work.
- **Only the welcome shows Settings otherwise.** With no project open, the welcome draws the
  same component with Done. That is the one place where Settings already covers the window.

## The decision

**Settings is shown over the window, never as a tab.** Whatever way it is opened (⌘,, the app
menu, the palette, a right-click "Project settings…" or "Workspace settings…", a link from the
Inbox, a question, a refusal or a notice), the project window shows Settings over everything
but the title bar and the project rail, until the person leaves it.

1. **Settings covers the window; it does not replace the work.** The project views underneath
   stay mounted and keep running: chats keep working and terminals keep their output. They are
   told they are not in front, the existing kept-behind path, so their dialogs, window keys and
   native child webviews are held by code that already exists. Leaving lands where the person
   was, unless they changed projects on the rail.
2. **The title bar and the project rail stay live.** The rail, the title bar's workspace chips
   and the project switcher change what Settings shows, never its level. The needs-you hand
   and the kill switch stay in reach.
3. **One place, one level at a time, with a named target.** The header says what is edited:
   "You · This machine, every project", "Project · ‹name›" or "Workspace · ‹name› in ‹project›".
   An explicit entry opens at its own level; ⌘, opens at the focused workspace's level, else
   the project's.
4. **Nothing about Settings is a tab.** It is never restored at launch, never sits in a strip,
   is never pinned and is never torn off. Saved layouts that still hold a Settings tab drop it.
5. **The welcome's Settings is the same component**, at You, as today.

The words: Settings **covers** the window. It is never called a layer (the glossary's
**Level** avoids that word) or a mode (**Mode** is a glossary term already).

## Alternatives rejected

- **A tab, re-keyed so there is one per level or one per window.** It keeps every fault of a
  tab: it still sits in a strip, crowds the work, is restored, pinned and torn off, and the
  person still has to read a tab's title to know what a change applies to.
- **A modal from the dialog family** (ADR 0104). Dialogs are 600 or 800 px wide, which Settings'
  tables don't fit, and no dialog opens another, which Settings needs (New persona, New
  workspace, the forge sign-ins, the confirmations).
- **A separate OS window.** Plane events reach only the plane's own windows, so its values go
  stale and its writes are refused; its saves don't redraw the windows that show the project;
  the window-local events Settings uses to talk to the project view are dead in another
  webview; its commands need a capability set of their own; and a new window kind under ADR 0033
  touches menus, focus, quit and dock reopen, with platform differences on top (fullscreen
  Spaces, Wayland). The first estimate was 16 to 20 tickets with five spikes, against about
  twelve for the cover.
- **A mode that replaces the work** with Settings while it shows. It unmounts the work, so it
  loses the exact restore that keeping the views mounted gives for free, and "mode" is already
  a glossary word.

## Supersedes

This record supersedes the phrase **"Settings tab"** (and "settings tab", "Project settings
tab", "Workspace settings tab") wherever an earlier record uses it. Those records are not
edited; read the phrase as **Settings**, at the level the sentence names:

- [ADR 0048](0048-a-project-chooses-among-the-extensions-this-machine-approved.md)
- [ADR 0050](0050-a-harness-plugin-is-chosen-per-project-through-one-adapter-per-harness.md),
  and its amendments of
  [2026-10-21](0050/2026-10-21-codex-turns-a-plugin-off-per-chat-and-every-harness-a-skill.md)
  and [2026-10-27](0050/2026-10-27-purlis-stops-choosing-other-harnesses-plugins.md)
- [ADR 0051](0051-the-app-saves-the-plane-and-each-repo-by-a-mode-the-project-declares.md)
- [ADR 0056](0056-the-repo-named-charter-is-the-app.md)'s amendment of
  [2026-09-25](0056/2026-09-25-the-plugin-is-called-charter-406.md)
- [ADR 0058](0058-an-opencode-chat-loads-charters-shim-for-that-session-alone.md)
- [ADR 0096](0096-your-sandbox-level-is-yours-and-is-kept-on-this-machine.md)
- [ADR 0100](0100-a-skill-is-installed-from-a-git-source-as-a-pinned-copy-and-never-updates-by-itself.md)'s
  amendment of [2026-10-23](0100/2026-10-23-skill-sources-as-built.md)
- [ADR 0128](0128-your-sign-in-brokered-one-approach-for-every-forge.md)

What each of them decided about a setting (its key, its file, its level, its save's refusals)
stands. Only where the setting is shown changes.

## Consequences

- **Watching a chat beside Settings is lost**, on purpose. While Settings shows, the work is
  covered; a person who wants to compare a setting with what a chat does goes back and forth.
  ADR 0033's one window per project is kept rather than broken for this.
- **A pop-out may come later.** If watching beside Settings is missed, the answer is a Settings
  window of its own, with the costs listed above paid on purpose, not a tab coming back.
- **Two windows may both show You.** Until the separate `layout.json` cross-window fix lands,
  they can overwrite each other's You preferences. That is today's bug, unchanged by this record.
- **Some views stay tabs or dialogs.** Devices, Keyboard shortcuts, Saving, Skill studio, Vault,
  Persona, the harness card, harness setup, repo instructions, first task and the theme views
  stay tabs, because they are read beside the work. Extensions, About, Doctor and Updates stay
  dialogs.
- **Every way in goes through one entry**, which carries the level, the target and where the
  person came from, so a link from a chat can offer "Back to ‹chat›".

## Amendments

Each is a file of its own, by its date, in [`0137/`](0137/).
