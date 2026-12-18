### Fixed

- **A chat is told what became of its held merge.** After you press Merge, Enqueue or Don't
  merge on a chat's merge Ask, the chat's next turn says what happened, once: merged (with the
  merge commit), put in the merge queue (and later, whether the queue merged it or it left),
  refused by the forge in its own words, put away, or asked again because what you were shown
  changed. You no longer have to tell it yourself (#9920).
