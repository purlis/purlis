### Fixed

- **Your old nevers are sealed as a project opens, before any chat starts.** A chat that
  started or came back at launch before the window read the project's answers no longer runs its
  whole life in the deny state's sandbox. A nevers file that does not read now refuses only
  dispatches between personas, as it did before the sealed answers, not every chat in the
  project. Doctor and the window call a file safe to delete only when purlis no longer reads it,
  so `sandbox-grants/<key>.json`, `inbox/rules.json` and `app/dispatch-never.json` are kept (the
  M1 review, R-M2).
