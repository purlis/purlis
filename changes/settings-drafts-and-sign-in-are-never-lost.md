### Changed

- **A Settings draft and a running pool sign-in are never lost.** What you type under Edit as
  TOML or Edit as JSON is kept when you press Done, switch projects or go back to a chat, and is
  there again when you open the file. A quit, a project's close and a workspace's removal ask
  about it first, a project moved to another window takes it along, and Keep editing opens
  Settings at the editor. When the file changed on disk under your edit, the question offers only
  Keep editing or Discard. The project's rail icon, its row in the project switcher and the file's
  entry in Settings carry the dot with "a settings draft not saved". Leaving Settings while a
  pool signs in through the inline strip asks first, and Quit from the command palette asks over
  Settings instead of closing it. Discard and leave ends that sign-in; one you don't end is
  still saved when its login finishes. A workspace's
  draft follows a rename, and when a workspace is removed outside the window, purlis says that its
  draft went with it. A pool's sign-in keeps running while you look at other pages of Settings.
