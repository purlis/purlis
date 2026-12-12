### Added

- **Read and edit an issue from the Work view.** A row opens the issue's detail pane: its
  description, rendered as Markdown and read from GitHub or GitLab as it stands now, its labels,
  milestone, assignees and linked chats, and a way to its page. **Edit** changes the description,
  the labels and the milestone, and nothing reaches the forge until you press **Save**, which
  sends only what you changed and says plainly when the forge refuses it. A control you have no
  rights for on the repo isn't drawn at all: without triage rights there is no label control.
  Each save is listed in the forge-write log.
