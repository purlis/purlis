### Fixed

- **`purlis doctor --fix persona-agents` settles a parent and its child in one run**, names the
  persona whose `model:` holds a parent's line back, and sees a persona called `readme`. In Ask a
  persona, Ask keeps the keyboard after a refusal even when the places can no longer be read: it
  stays unavailable and says why (#9841).
