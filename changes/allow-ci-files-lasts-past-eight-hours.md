### Fixed

- **Allow CI files lasts until you revoke it, not eight hours.** GitHub's sign-ins last eight hours
  and purlis renews them, but the second sign-in that allows CI files was kept without what renews
  it. So the first CI-file push you approved after it ran out was refused, and you were asked to
  allow CI files again, about once a day (#8543). purlis now renews it before it pushes. If GitHub
  refuses the renewal (you revoked purlis there, or it went unused too long), the ask says so and
  asks you to allow CI files again. You need to allow CI files once more after this update, and
  that one lasts.
