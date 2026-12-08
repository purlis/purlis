### Fixed

- A long command whose `env -S` string or option holds many substitutions among quotes or
  backslashes (`env -S "x$(…)$(…)…"`, `env -S x$(…)''$(…)''…`) is now checked quickly too. Before,
  it took close to two seconds at 64 KB (#9219).
