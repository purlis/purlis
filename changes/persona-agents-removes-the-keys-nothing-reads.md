### Changed

- **`purlis doctor --fix persona-agents` removes the persona keys nothing reads.** It takes out
  `agent-tools:`, `memory:` and a `model:` that names no profile this machine offers or the
  project carries, and says for each what it held and what a chat as that persona now has.
  `agent-tools` is not coming back as an allow-list; `disallowed-tools:` is how a persona denies
  a chat a tool. `purlis persona lint` names the fix (#1460).
