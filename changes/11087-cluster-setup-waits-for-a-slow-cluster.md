### Fixed

- **Check the cluster waits for a cluster that is far away** (#11087). Each question has its own time
  limit, longer where a program signs you in, and the whole check can take four minutes. A cluster that doesn't answer in time is
  said not to have answered, with Check again, and never to lack something.
