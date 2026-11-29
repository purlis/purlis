# Amended for #7983, the runner machines' images are pulled by digest, 2026-11-28

The machine without Docker and the one that boots systemd are where RR-14's bootstrap and RR-15's
supervision are tested in CI's `remote-parity` job. Their images were built in every run, from
Alpine's CDN and Ubuntu's mirror, and one mirror that did not answer failed eleven fault tests as
"the fixture is missing".

1. **Both images are built once, from main, pinned by digest and pulled**, as ADR 0123's amendment
   of the same day sets out for all four of the CI seam's machines (`tests/parity/fixture-images.json`,
   `.github/workflows/parity-fixture-images.yml`). What RR-14 and RR-15 test on them is unchanged.
