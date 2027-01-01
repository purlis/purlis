# Noted 2026-12-21: an eighth type step, for the large title (purlis#10100)

This record is superseded by
[ADR 0097](../0097-a-theme-is-bounded-data-and-may-set-every-token.md); the scale it set is
still the core's default geometry. That scale has an eighth type step above the others,
`--font-size-2xl`, 26px at the 14px root (`calc(26rem / 14)`), for the phone design the person
approved on 2026-12-21 (`docs/phone-app-design.md`): the large title over a tab's first screen,
34 points at a phone's text size. It is the large title role's alone
(`.ui-text-large-title`, `app/src/primitives/text.css`), and `app/src/primitives/text.test.ts`
holds that nothing else reads it. `--font-size-xl` stays the mark step.

The step is core geometry like the rest: `app/src/theme/geometry.css` gives it its value,
`app/src/theme/geometry.ts` names it, and a theme may set it from 20 to 36
(`purlis_core::theme::geometry`, `font-size.2xl`).
