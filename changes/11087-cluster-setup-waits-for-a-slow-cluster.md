### Fixed

- **Check the cluster waits for a cluster that is far away** (#11087). Each question has its own time
  limit, and the whole check can take a minute and a half. A cluster that doesn't answer in time is
  said not to have answered, with Check again, and never to lack something.
