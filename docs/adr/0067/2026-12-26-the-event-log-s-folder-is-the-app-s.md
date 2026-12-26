# Amended 2026-12-26: the event log's folder is the app's

Section 5's third class, human powers, holds one more folder of purlis's data home:

- **`<data>/events/`, the host's event log** (ADR 0066, ADR 0068), with everything below it: each
  device's `events.jsonl` and its sealed segments, the lock its one writer holds (`events.lock`) and
  the key of its args digests (`args.key`). It is denied to every sandboxed chat, reading and
  writing, in every harness, at the full sandbox and at the floor
  (`Class::HumanPowers`, `Access::ReadWrite`).

*Why:* the log is the app's record of every chat on the machine, and the app and its session host
are all that open it. A chat needs none of it. What a chat is told from the log, such as what the
person edited since its last turn, its hook asks of the app. The whole folder is held and not its
files by name, so a segment sealed later is held too, and a file that cannot be opened cannot be
locked.

*As built:* one denial in `purlis_core::sandbox`, beside the data home's other folders, on
`purlis_core::eventlog::EVENTS`. Claude Code on macOS takes it in its settings. Codex and opencode,
and every sandboxed chat on Linux, take the same list through purlis's own wrap. Windows has no
sandbox backend, so nothing changes there.

- `sandbox::event_log_tests` holds it in what each harness is compiled to, for macOS and Linux, at
  both levels.
- `the_event_logs_folder` tries it through Claude Code's own sandbox on macOS, at both levels, and
  the app then opens its log there.
- `a_runners_chat_reaches_neither_its_link_key_nor_what_holds_it` tries it inside purlis's wrap on
  Linux, at both levels.
