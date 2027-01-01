### Fixed

- **A chat a project's home runs holds up a rename or a removal, as any running chat does.** Renaming
  or removing a workspace, and removing a persona, names it and asks you to close it first, also with
  no window open. What the Skill studio keeps for such a chat stays while the home has it (part of
  #10618).

### Changed

- **Where purlis can't read which chats are open, it says so and does nothing.** A rename, a removal
  or a move into `repos/` names the file to look at. In a terminal, another project's record of open
  chats that can't be read makes purlis say it can't tell where it runs, and what to do about it.
