Taken for #426 part B6a-1a (Layout options and Export layout) on 2026-12-26 from
`vite build --mode demo` of the branch, the same way as parts B2 to B4's below
(Playwright 1.66, Chromium, the pinned image, reduced motion, UTC, demo notice
dismissed). The edit toolbar now has *Layout options* between *Reset layout*
and *Done*, so every image in edit mode was taken again under its own entry's
conditions: `dashboard-edit-desktop`, `dashboard-edit-place-desktop`,
`dashboard-edit-drag-desktop`, `dashboard-narrow-edit-desktop`,
`dashboard-modeoff-edit-desktop`, `dashboard-empty-edit-desktop`,
`dashboard-edit-unavailable-desktop-{dark,light}` and
`dashboard-edit-add-card-{desktop,mobile}-{dark,light}` (the phone toolbar
fits on one row). New: `dashboard-edit-options-desktop-{dark,light}`
(1440×900, 2×: the popover open with *Your layout* and *Export layout*) and
`dashboard-edit-options-mobile` (390×844, 3×, dark, the demo's viewer: the
bottom sheet). axe (WCAG 2.x A/AA plus `target-size`) found nothing in any of
them.
