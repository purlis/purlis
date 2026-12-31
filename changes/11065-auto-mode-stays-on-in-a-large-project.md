### Fixed

- **Claude Code's auto mode stays on in a large project.** purlis gave each Claude Code chat a list of
  protected paths that grew with the project's workspaces and clones. Past about 1 MB of rules, Claude
  Code turned auto mode off and asked you about every action. The list now stays short however large
  the project is, and protects the same paths. Restart a chat to give it the shorter list (#11065).
