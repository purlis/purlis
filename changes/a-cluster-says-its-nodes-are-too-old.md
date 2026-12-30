### Added

- **Pool setup says when a cluster's nodes are too old for runners.** Chats on a runner need a node
  with Linux 6.12 or later. Check the cluster, the Pool step and `purlis-cluster-operator doctor`
  now name the nodes that are older before a pool is made, and say so where your sign-in may not
  list nodes.
