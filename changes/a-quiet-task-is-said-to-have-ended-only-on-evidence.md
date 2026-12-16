### Fixed

- **A quiet task's note says its command may have ended only when purlis saw it end.** Once a
  look finds nothing still running the command a task waits on, the note says so at once, rather
  than holding back until the time the task said it would wait has passed. And when purlis cannot
  look at all (`lsof` missing, failing or too slow), even on its first look at 20 minutes, the
  task is held to be still waiting, never said to have ended; if purlis still cannot tell after
  two hours, the task is noted as possibly stuck (#9690).
