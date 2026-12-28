### Fixed

- **A task that ended while no purlis window was open is reported once.** The chat that asked for
  it could be handed the same "ended without a report" twice when a window came back. That chat is
  now told of it once, and a copy kept for its workspace goes once it has read the report (#2226).
