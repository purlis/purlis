### Fixed

- **A quiet task's note says its command may have ended only when purlis saw it end.** Once a
  look finds nothing still running the command a task waits on, the note says so at once, rather
  than holding back until the time the task said it would wait has passed. When a look fails
  (`lsof` failing or too slow), even the first one at 20 minutes, the task is held to be still
  waiting and never said to have ended. If no look has worked after two hours, the task is noted
  as possibly stuck, without saying its command still runs. On a machine with no `lsof`, or where
  purlis is not told the task's process, the task is still noted at 20 minutes: the note says
  purlis cannot tell there whether the command still runs, so it may have ended (#9690).
