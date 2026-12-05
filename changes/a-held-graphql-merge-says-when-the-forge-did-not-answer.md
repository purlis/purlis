### Fixed

- **A chat's held GraphQL merge says so when the forge did not answer.** If the forge didn't
  answer when purlis asked which pull request the merge was for, the chat used to hear that purlis
  could not read its request. Now it hears that the forge didn't answer and that it can send the
  same request again. That read is also made once, not once for each of the chat's repos on the
  host.
