### Fixed

- **The cluster operator can be installed again from Pool setup** (#11087). Its image is applied with
  the rest of it, once, and a cluster where the image was set with `kubectl set image` works too. When a
  part of the install fails, the message names the step that failed. The operator's image must be a
  plain image name with its digest.
