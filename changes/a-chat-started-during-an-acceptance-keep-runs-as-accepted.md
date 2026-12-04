### Fixed

- **A chat that starts while purlis is keeping your policy acceptance no longer runs strict for
  its whole life.** Keeping an acceptance writes its seal to the keyring before the record. A
  chat that read the acceptance between the two found them out of step, read it as broken, and
  ran with every dispatch denied until it was closed. A read now waits for the keep in progress
  to finish.
