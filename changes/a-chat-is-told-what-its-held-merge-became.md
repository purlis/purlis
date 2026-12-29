### Fixed

- **A chat is told what became of its held merge.** After you press Merge, Enqueue or Don't
  merge on a chat's merge Ask, the chat's next turn says what happened, once: merged (with the
  merge commit), put in the merge queue (and later, whether the queue merged it or it left),
  refused by the forge in its own words, put away, or asked again because what you were shown
  changed. A request someone closed on the forge is told as closed, never as queued, and Stop
  waiting on a queued request tells its chat that purlis watches it no longer. You no longer have
  to tell it yourself (#9920).
