### Changed

- **The approval question settles like an ask does.** _Open project_ and _Open it anyway_ take a
  press once the question has stood for a moment, as an ask's answers do, and say so when pressed
  sooner. _Cancel_ answers at once (#11035).
- **A press counts from when it begins.** On an ask, an update and the approval question, a press
  that began before the answer was ready does nothing, however long it is held (#11035).

### Fixed

- **An error in one dialog leaves the rest as it was.** What you typed in one dialog stays when
  another fails as it closes, and a sign-in, a restart question or _Remove pool_ that cannot be drawn
  no longer takes the window with it. Where _Reopen your sessions?_ cannot be drawn, the window says
  that Close reopens them all (#11035).
- **_Save and leave_ says how it ended when you come back to its project**: why it was refused, or
  that your changes are saved, with _Leave_ to go on (#11035).
- **The keyboard goes back to where you were** after a second project's approval question (#11035).
- **The keyboard can scroll the approval question** where what it lists is taller than its room
  (#11035).
