### Changed

- **The forge-write log bounds what one chat's refused requests add to it.** The first 100
  requests the forge route refuses a chat are each listed. After that, one line says how many
  more were refused, at most once an hour and when the chat ends. That line is written by the
  next refusal after the hour or by the chat's end, not by a timer, so if purlis crashes before
  the chat ends, the count since the last line is lost. Every write the route lets through, and
  every write the window, a command or a trigger makes, is still listed.
