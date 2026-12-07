### Fixed

- **A chat's `git clone` of a folder on this machine is checked against the repository git
  would clone** (#9153). The source is found as git finds it (`<path>/.git`, `<path>`,
  `<path>.git/.git`, `<path>.git`, or a bundle file), with no folder above it asked, so a bare
  repository inside another checkout is judged by itself and not by the checkout around it. A
  source named without its `.git` suffix is checked too. A source git does not answer for is
  refused, and the refusal names the source. A bundle file is refused, because its files cannot
  be listed before git unpacks it.
