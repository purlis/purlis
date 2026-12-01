### Fixed

- **Cancel during a chat's start now stops the send of its code to the runner at once.** Before,
  a large first send kept going for minutes after Cancel, until it finished or stalled. The runner
  takes none of a send cut short, and the step's log line reads `cancelled`. A send whose link
  drops mid-send now names the cause `ended` on its log line (#8495, #8496).
