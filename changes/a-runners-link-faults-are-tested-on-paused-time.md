### Changed

- **Sends to a pool's runner are now tested against a link that drops.** The tests can cut a
  runner's link part way through a send, hold the relay while it links again and then bring it
  back, make a runner stop out of memory, and stand in for an older relay or runner. They run
  on simulated time, so a passing test never waits in real time. One test records how a send fails today
  when the link ends while the runner takes the code: it is reported as not answered. The work
  that makes such sends wait and try again will change that test (#9344, part of #9337).
