### Fixed

- **A phone's message is no longer refused because of something the window sent by itself.** When
  the session host was too busy to take a focus or mouse report from a chat's pane, purlis took it
  for lost typing, and refused messages from your phone until you sent the chat a line on your
  computer. Scrolling over a hibernated chat, or clicking in it, no longer counts as typing either,
  or wakes it. The log now says when something a pane sent did not reach its chat, and why (#10601).
