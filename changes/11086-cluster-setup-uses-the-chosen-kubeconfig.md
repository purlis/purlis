### Fixed

- **Every step of a cluster's Pool setup uses the kubeconfig file chosen on Where** (#11086).
  Check the cluster, each part of Install, making the pool and the background check for your admin
  all read that file, its context and its sign-in plugin. **Where** can be opened again once it is
  done: it shows the file and context in use and lets you change them, and the later steps are then
  read again.
