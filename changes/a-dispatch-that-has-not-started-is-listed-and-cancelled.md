### Fixed

- **A dispatch that has not started can be seen and cancelled.** A task whose start is still
  under way is listed under its chat number as being started, and cancelling it takes effect
  once its chat starts. A task whose chat never started, for example after the dispatch timed
  out while its branch folder was cut, is listed under its number and is no longer said to be
  orphaned by a restart. Cancelling it ends its dispatch, so its branch folder can be removed.
  Before, such a task blocked a new dispatch of the same name while no list showed it and no
  cancel took it (#8371).
- **`dispatch wait` on a busy app says the task is still running.** A wait the app answered
  too late said that the app did not answer. Now purlis asks again where the task stands and
  says it is still running (#8370).
- **A held dispatch run again is decided afresh.** A dispatch the person kept blocked, or one
  that waited on memory and was given up, is no longer told it is held when run again. One
  that waited on memory and then started is found when it is run again, so it does not start
  twice (#8412).
