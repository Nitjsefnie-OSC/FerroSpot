Taken for #556 (the Networks page in the same page frame as the others) on
2026-12-30 from `vite build --mode demo` of `fix/networks-page-frame`
(`c60b919f`), Playwright 1.66
(Chromium, the pinned image, `--disable-dev-shm-usage`), reduced motion,
UTC, signed in unless named, demo notice shown, each image at the viewport,
scale and theme it had before. Every image here shows the page in the shared
frame: on a desktop the heading and cards start at the content edge instead
of a centred 48rem column, and on a phone the space under the `h1` is 8 px
instead of 24 px. The clock is the one each scene's earlier take used, or an
idle moment of the demo loop where the earlier take was idle.

- **Networks, both modes or YSF off** (clock 2026-12-23 12:02:30Z):
  `networks-desktop` and `-desktop-dark` (1280×800, 2×, `?demo-off=YSF`),
  `networks-mobile` and `-mobile-dark` (390×787, 2×, touch, `?demo-off=YSF`),
  `networks-none-on-mobile` (390×787, `?demo-off=DMR,YSF`) and
  `networks-help-open-mobile` (390×844, the DMR *How this works* opened).
- **Signed out** (`?demo-viewer`, 12:02:30Z): `networks-signed-out-desktop`
  (1280×800, 2×) and `networks-signed-out-mobile` / `-mobile-dark`
  (390×787, 2×, touch).
- **Parrot** (`?demo-parrot=`, 2026-12-19 12:02:30Z):
  `networks-parrot-good-desktop-light` (1280×967), `-poor-desktop-dark`
  (1280×800) and `-poor-desktop-light-de` (1280×800, locale `de-DE`), all 2×.
- **M17** (`?demo-m17`, 2026-12-24; Pixel 7 for `-mobile-`, 1280×800 at 2×
  for `-desktop-`): at 12:00:34Z `networks-m17-signed-in-mobile-light` and
  `-desktop-dark`, `-match-mobile-light` (M17-XOR picked, module A),
  `-invalid-mobile-light` (*m17-xor*, M17-XOR picked, module 7, Enter),
  `-no-list-mobile-light` (`=no-list`)
  and `-signed-out-mobile-light` (`&demo-viewer`); at 12:01:50Z
  `-linking-mobile-dark` (right after *Link to M17-XOR A*), `-linked-mobile-light`
  (4 s later) and `-still-linking-mobile-light` (`=live`, M17-EUR B, 20 s
  with no answer); at 12:00:50Z `-waiting-call-mobile-light` (*Link to
  M17-XOR A* while a call is on air).

Taken from the build of this branch merged with `main` after #847 and #610
part B, with the demo notice dismissed and the scene each of those entries
describes (`2026-12-30-847-m17-refused.md`,
`2026-12-29-610-b-keep-after-restart.md`):
- **#847** (2026-12-19 12:00:34Z, `?demo-m17=failed`, the M17 tile in view):
  `networks-m17-refused-desktop-light`, `-refused-mobile-dark` (390×844),
  `-refused-why-mobile-light` (the (i) tapped open),
  `-refused-signed-out-desktop-dark` (`&demo-viewer`) and
  `-unlisted-module-desktop-light` (`?demo-m17`, *M17-DEMO* picked, module
  B, *Link to M17-DEMO B* pressed, the hotspot's answer replaced in the page
  with #820's `422`, word for word). `networks-m17-320-200pct`: 320×2600 at
  2× with the root text at 200 %, in the refused state.
- **#610 part B** (2026-12-19 12:02:30Z): `networks-keep-ysf-desktop-light`
  (*america* typed, *Link to US-America Link* pressed, the search cleared),
  `networks-keep-done-desktop-dark` (then *Keep after restart* twice),
  `networks-keep-dmr-dropped-desktop-light` (slot 2 switched to 91) and
  `networks-linked-desktop` (*us* typed, *Link to US-KCWide* pressed).

Not retaken, as the page frame doesn't show in them (each starts scrolled
below the heading at the same place in the same tile):
`networks-linked-mobile`, `networks-keep-ysf-mobile-dark`,
`networks-keep-confirm-mobile-light`, `networks-keep-error-mobile-light`,
`networks-parrot-usable-mobile-light` and
`networks-parrot-poor-viewer-mobile-dark`. The other images taken before the
merge came out the same from the merged build, pixel for pixel.

What `main` changed since the earlier takes shows too: the sidebar's footer
(icons for the theme and collapse), DMR before YSF, and the status bar's
chips. axe (WCAG 2.x A/AA, 2.2 AA with `target-size`) found nothing in any
of the 36 states taken.
