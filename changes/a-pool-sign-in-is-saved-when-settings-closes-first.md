### Fixed

- **A pool sign-in is saved when Settings closes before it says Signed in.** Closing Settings,
  or the line a sign-in opened from, no longer ends the sign-in's login on the runner: purlis
  follows it to its end itself, checks it, and once it is signed in lets go of the Inbox item
  that waited for it, as it does with Settings open. A sign-in left before it got its code is
  ended within two minutes, saying why. Cancel and Try again still end it at once (#10170).
