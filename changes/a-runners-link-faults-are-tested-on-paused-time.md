### Changed

- **Sends to a pool's runner are now tested against a link that drops.** The tests send through
  the window's own send, with real git at both ends, and can cut a runner's link part way
  through a send, hold the relay while it links again and then bring it back, make a runner
  stop out of memory, link two windows through one relay, and stand in for an older relay or
  runner. They run on simulated time, so a passing test never waits in real time. When a send
  does not land, the window now asks the runner's connector how the runner stands, and logs a
  runner that stopped. One test records how a send fails today when the link ends while the
  runner takes the code: it says the code did not reach the runner, as the relay was not
  answered. The work that makes such sends wait and try again will change that test (#9344,
  part of #9337).
