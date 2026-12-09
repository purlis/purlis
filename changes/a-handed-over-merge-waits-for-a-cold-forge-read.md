### Fixed

- **A chat's merge that purlis holds is asked again instead of refused as late.** A merge or
  enqueue that the forge route holds for your press, such as one for a pull request that changes
  CI files, was refused every time with "the forge did not answer in time". The app gave its
  read of the pull request the hook's 1.2 seconds, and GitHub often takes longer than that on a
  cold connection. purlis now waits up to 10 seconds where no hook is waiting, and still refuses
  a merge it cannot read. When the read is late, the refusal names the pull request and how long
  purlis waited.
