### Fixed

- **A press counts from when you made it, not from when a busy window got to it.** An answer that
  grants waits until it has stood still for a moment, so that a press meant for what was there
  before does nothing. While the window was busy, the time a press spent waiting counted towards
  that moment, so the guard was weakest when things moved late. The second of two quick presses no
  longer answers what came under it after the first, either (#11194).
- **The wider scopes under a notice, and an answer it asks once more, wait until they have stood
  still**, as the answers on its line do. This holds for a sandbox block, a question about several
  tasks, a chat's tasks without the sandbox and what a chat's browser asks (#11192).
