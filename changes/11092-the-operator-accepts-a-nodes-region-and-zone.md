### Fixed

- **Runners start on clusters that label pods with their region and zone, such as Oracle's OKE.**
  The cluster operator now accepts `topology.kubernetes.io/region` and
  `topology.kubernetes.io/zone` on a runner's pod, and still refuses every other label it doesn't
  know. When it refuses, it names every label and annotation it did not accept, and adding a pool
  shows that whole reason in place of advice to wait longer. Update the cluster operator to get this
  (#11092).
