Captured 2026-12-29T22:10Z from the demo build at commit `781c97cf`.

Taken for #571 (Network logins, MQTT, Host files and Security follow the
help-text rule), after merging `main` @ `d2f0f8bc` into
`hermes/571-settings-followups`.

**How:** `npm run build:demo` of the branch (node 26.15.1, full ICU), served
from a playwright-core script in the pinned Playwright 1.66 image (Chromium,
`--disable-dev-shm-usage`), reduced motion. Desktop is 1280×800 at 2×, phone
is Pixel 7 (390×844), each in the theme it had before; the new shots are in
the theme their name says.

**New:** `settings-networks-password-tip-desktop-light` and
`settings-networks-password-tip-mobile-dark` (a BrandMeister password's (i)
open), `settings-mqtt-external-desktop` and `-dark` (an external broker:
*Topic prefix* says *Default: no prefix*, the *Certificate authority file*
line), `settings-hostfiles-dmrids-desktop-dark` (the DMR IDs row: its line,
(i) and the empty source's *Default:*), `settings-hostfiles-credit-tip-desktop`
and `settings-hostfiles-credit-tip-mobile-dark` (DVRef's terms and the
generator behind the heading's (i)), `settings-security-desktop-dark` and
`settings-security-tip-mobile-dark`.

**Refreshed:** the other `settings-networks-*` shots (the BrandMeister API key
field from #892/#893 now shows in them), `settings-ysf-startup-*`,
`settings-ysf-picker-*`, `settings-mqtt-desktop`, `settings-security-desktop`
and `-mobile` (with main's HTTPS section), and
`settings-hostfiles-{desktop,dark-desktop,mobile,open-*,tip-desktop}`.

**Not retaken:** `settings-networks-custom-rule-mobile`,
`settings-networks-talkgroups-review-mobile`,
`settings-hostfiles-mistake-desktop` and `settings-hostfiles-own-*`: the demo
can't reach those states.

**axe** (WCAG 2.2 A/AA tags plus `target-size`): 0 on every desktop shot.
On some phone states `target-size` flags a control partly under the sticky
status bar at that scroll position (*Remove BM*, a network's switch); it
depends on where the page is scrolled, not on this change.
