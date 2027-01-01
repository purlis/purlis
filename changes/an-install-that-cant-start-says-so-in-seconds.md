### Changed

- **An install that can't start says so in seconds.** Where your cluster refuses the pod (a full
  quota, a policy) or can't download the image, Pool setup stops waiting and shows the cluster's own
  reason, and no longer waits three minutes first.
