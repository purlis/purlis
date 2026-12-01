# Amended 2026-11-29: the trash and the removal records are the app's

**Built by A3a (#8146)**, map #7990, on §5 (purlis's own records), as worded in the design's
§8.4 (D14.1, D10.3, D10.2). *Decided by the steward under those rulings.*

Every chat is denied reading `<data>/app-state/<clone key>/trash`, by its fixed path, beside the
2026-10-28 write denial of app-state (`sandbox.rs:1549-1571`). Every chat is denied reading and
writing `<project>/<state folder>/trash` under every spelling of the state folder, as the vaults
rows are (`sandbox.rs:2378-2389`). Neither is a pattern, so every backend holds both
(`sandbox.rs:1505-1509`). The broker refuses a chat's writes and deletes under `refs/purlis/`.
The new app-state stores (`removing/`, `trash/`, `removed-folders/`, `sweep-consent.json`,
`setting-hold.json`, `folders-seen.json`, `clock.json`, `sweeper.lock`, `reserve`, and in `removing/` the kept
manifests `<mark>.manifest` and the restore records `<mark>.restore.jsonl`) are trusted app state under the
2026-10-28 amendment (`2026-10-28-trusted-app-state-lives-in-the-data-home.md`).

*As built (A3a):* the read denial of the app state's trash is
`purlis_core::sandbox::app_state_trash_held`, in every data home, for this project's clone key
and for every other project's whose app state is there when the chat starts; the project's is
in `kept_by_purlis`, under each spelling of the state folder and where `$PURLIS_HOME` puts it.
The line numbers above are those of the design's reading of `sandbox.rs` at `7b8920d0ae`. The
broker's refusal under `refs/purlis/` is not built here.
