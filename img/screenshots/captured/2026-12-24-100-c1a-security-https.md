Taken for #100 part C1a (Settings → Security's Sign-in and HTTPS sections,
fs-ux's UI criteria lines 1 to 7 and 14) on 2026-12-24 from `vite build --mode
demo` of the branch on `main` @ `11b9d7d2`, Playwright 1.66 (Chromium, the
pinned image, `--disable-dev-shm-usage`), reduced motion, signed in, 2×
pixels, clock 2026-12-19 12:02:30Z. Retaken: `settings-security-desktop`
(1280×800, light) and `settings-security-mobile` (390×844, light), now with
both sections and HTTPS on with own files, and `security-save-failed-desktop`
(dark, *Save* answering 500, through a wrapper over the demo's fetch). New:
`settings-security-https-on-desktop` (light) and `-on-desktop-dark`,
`settings-security-https-degraded-desktop` (light) and `-degraded-mobile`
(360×740, dark, scrolled to HTTPS), `settings-security-https-error-desktop`
(light) and `settings-security-https-off-mobile` (360×740, light), from
`?demo-https=<state>`. axe (WCAG 2.x A/AA plus `target-size`) found nothing in
any of them, nor in starting, error (dark), degraded (light) and off (dark),
nor at 320 px with text at 135 %.

Retaken on 2026-12-29 after merging `main` @ `c5f2195b`, the same way and
with the same script: the six desktop shots (`settings-security-desktop`,
`security-save-failed-desktop`, `settings-security-https-on-desktop` and
`-on-desktop-dark`, `-degraded-desktop`, `-error-desktop`), because the
settings list beside the page now ends with *Account* (#701). The three phone
shots came out byte for byte the same and aren't retaken. axe found nothing in
any of the 15 states again.
