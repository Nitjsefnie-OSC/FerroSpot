Taken for #610 part B (where a link returns, and *Keep after restart*) on
2026-12-29 from `vite build --mode demo` of the branch `hermes/610-keep-web`,
Playwright 1.66 (Chromium, the pinned image, `--disable-dev-shm-usage`),
reduced motion, signed in, UTC, clock 2026-12-19 12:02:30Z, demo notice
dismissed, 2× pixels: desktop 1280×800, phone 390×844 with touch. The demo's
YSF now starts on DEMO-REFLECTOR with *Unlink after* 15 min and the return
switched on. New, each on the Networks page after *america* was typed and
*Link to US-America Link* pressed: `networks-keep-ysf-desktop-light` (the
line *Returns to DEMO-REFLECTOR on restart or after 15 min without traffic.*
with **Keep after restart** beside it), `networks-keep-ysf-mobile-dark` (the
same, the button under the line), `networks-keep-confirm-mobile-light` (the
inline question: *Start on US-America Link?*, *Default link: DEMO-REFLECTOR →
US-America Link.* and the YSFGateway restart note),
`networks-keep-done-desktop-dark` (*US-America Link is now the default
link.*, no line and no button left) and `networks-keep-error-mobile-light`
(the hotspot's refusal with *Try again*; the demo always saves, so the keep's
answer was replaced in the page with a `422` carrying the server's sentence
for a reflector its list lost). `networks-keep-dmr-dropped-desktop-light`:
slot 2 switched to talkgroup 91, *Dropped on restart.* under it.

Retaken, light unless named: `networks-linked-desktop` and `-mobile` (*us*
typed, *Link to US-KCWide* pressed: now with the line and the button),
`change-reflector-desktop` (1280×900, 1×, dark: the sheet's line reads
*Linked to DEMO-REFLECTOR (default)*), and `settings-modes-desktop` and
`-dark` (the whole page: *Unlink after* 15 and the return switch on, from the
demo's config).

`networks-signed-out-desktop`, `-mobile` and `-mobile-dark` (`?demo-viewer`)
were taken from this build and from `main`'s (`f37b9924`) with the same
script and are the same byte for byte, so they stay as they are: someone
signed out sees no line and no button. axe (WCAG 2.x A/AA plus
`target-size`) found nothing in any of the 18 states taken, which include
the line and the question at 320 px wide (nothing runs sideways; the button
is 142 × 44 px on a phone, 142 × 36 px on the desktop) and the question and
the error in the dark theme. Not retaken: other Settings images that show the
YSF fields of Modes inside a larger flow.
