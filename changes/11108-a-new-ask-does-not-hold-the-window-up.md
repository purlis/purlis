### Fixed

- **A new ask holds the window up far less.** When a chat asked for you, or you answered one,
  purlis drew the whole window again, which could catch your typing in a project with many chats.
  Now an ask draws what shows it: its count, the lists of the project in front and the chat's own
  pane. A permission prompt also moves its chat in the list, and that still draws the window's
  frame once, but no longer the whole project (#11108).
