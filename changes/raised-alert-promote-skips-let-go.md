### Fixed

- **An alert waiting behind another no longer shows "2 of 2" when the first is withdrawn in the
  same commit that ends an input composition or moves focus off the window.** The queue no longer
  opens an alert that is leaving, whichever event asks it to look (#9158).
