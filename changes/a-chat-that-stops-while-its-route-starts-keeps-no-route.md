### Fixed

- **A chat that stops while its forge route is still starting keeps no route.** Its start reads
  the project's repositories from the forge first, which can take seconds. A chat that stopped
  during that read used to get its route afterwards anyway, with its listener still bound and
  its left-out repositories still on the doctor's `forge route` row until the app quit. Now the
  start keeps nothing for a chat that stopped meanwhile (#9833).
