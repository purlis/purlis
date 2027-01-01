### Changed

- **A key you type in a chat shows one frame sooner.** Its echo waited for a frame to be handed to
  the terminal and was drawn in the frame after. It is now handed over as it arrives, so the next
  frame draws it. Where the window is busy and its frames come late, that is one long gap less.
  Long output is still drawn once per frame.
