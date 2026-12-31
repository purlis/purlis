### Changed

- **The approval question settles like an ask does.** _Open project_ and _Open it anyway_ take a
  press once the question has stood for a moment, as an ask's answers do, and say so when pressed
  sooner. _Cancel_ answers at once (#11035).

### Fixed

- **An error in one dialog leaves the rest as it was.** What you typed in one dialog stays when
  another fails as it closes, and a sign-in, a restart question or _Remove pool_ that cannot be drawn
  no longer takes the window with it. Where _Reopen your sessions?_ cannot be drawn, the window says
  that Close reopens them all (#11035).
- **A save that was refused still says why when you come back to its project**, and the keyboard
  goes back to where you were after a second project's approval question (#11035).
