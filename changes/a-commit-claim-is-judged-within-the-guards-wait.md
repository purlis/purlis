### Fixed

- A chat's own `git commit` in a branch folder another chat holds could run unjudged on a busy
  machine: judging the claim parsed and checked the project's policy afresh and ran git twice,
  and the guard lets the commit through when the app's answer is late. The policy is now read
  once per text and the folders read in process, so a claim is judged in milliseconds.
