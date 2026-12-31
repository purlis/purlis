### Fixed

- **A runner the cluster refuses says why within about a minute.** When the cluster operator
  refused a runner while you added its pool, purlis waited out the whole time and never showed the
  operator's reason. It now stops once the refusal has stood for 75 seconds, and shows the reason.
