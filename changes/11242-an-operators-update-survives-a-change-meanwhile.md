### Fixed

- **Update the operator no longer stops with "the object has been modified"** (#11242). It could when
  the cluster wrote to the operator's Deployment in the same moment. purlis now reads it again and
  goes on.
