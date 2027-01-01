# An older cluster operator, as it was published

The plain install manifests of commit `a6f40e483` (2026-11-22), byte for byte, and in `image.txt`
the operator image main published of that commit. `kind.sh` installs them, then has this build's
Pool setup update them
(`crates/purlis-core/tests/it/an_older_cluster_operator_is_updated_on_a_kind_cluster.rs`).

They are a record, never edited: not with `operator/deploy/`, and not to make a run pass.
