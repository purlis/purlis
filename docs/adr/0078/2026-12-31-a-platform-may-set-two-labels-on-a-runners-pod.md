# Amended 2026-12-31: a platform may set two labels on a runner's pod

Issue #11092. The cluster operator holds a runner's pod to its template and to upstream's labels and
annotations before it vouches for the runner's link key. Some platforms, Oracle's OKE among them,
have pods carry their node's region and zone, and there it vouched for none.

1. **Two label keys are accepted, `topology.kubernetes.io/region` and `topology.kubernetes.io/zone`**,
   each with a valid label value that is not empty. Not their prefix, and no annotation. Every other
   label or annotation that is not upstream's still refuses the pod.
2. **They prove nothing.** The operator doesn't compare them with the node, which it has no right to
   read. Nothing of purlis's selects or trusts a pod by them: no network policy, no lookup, no
   decision. The pod's spec is held to the template as before.
3. **A key joins the list only by a review**, which says why it can't change what the pod is or who
   reaches it. The list holds each key with the check its value must pass.
4. **A refusal names every label and annotation it did not accept**, the first eight of each and how
   many more, never an unknown one's value.
5. **A desktop shows that refusal whole.** Where the wait for the operator ends and the Claim says
   `NotVouched`, adding the pool ends with the operator's words and offers no longer wait. The
   condition is not signed, so it only ever refuses.
