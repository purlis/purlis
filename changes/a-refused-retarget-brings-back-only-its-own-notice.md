### Fixed

- **When a chat is refused a retarget of a queued request, only that request's notice comes
  back.** Other "Merge queue not read" notices you dismissed stay dismissed. A retarget that
  arrives while purlis is asking the forge about a request whose merge ask has gone is still
  checked against the forge. That check waits at most a few seconds, so a slow forge no longer
  holds up a chat's forge calls. If the forge hasn't answered by then, the retarget is refused
  with "still checking whether this request is queued; try again shortly", not let through.
