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

**Retaken in PR #785 review round 1** (2026-12-29, same build and set-up),
in the states they were first taken in:
`settings-networks-custom-rule-mobile` (slot 2's own rule set through the
demo's config API first, as for #510: the *Options* field now has its (i));
`settings-hostfiles-mistake-desktop` (the *Talkgroup names* row closed by hand
with a download address the hotspot refuses; the demo answers the API inside
the tab, so the check was answered by wrapping its fetch with a 422 naming
`hostfiles.talkgroups.url`, as for #740 B1); and
`settings-hostfiles-own-desktop`, `-own-dark-desktop`, `-own-errors-desktop`
and `-own-tip-desktop` (two made-up M17 entries saved through the config API,
as for #740 B2a; the demo's own check finds the three bad lines). Each shows
the credit heading with its (i) and no inline terms or generator lines.
`settings-hostfiles-own-short-844x390`, `-own-errors-mobile` and
`settings-networks-talkgroups-review-mobile` don't show the changed text and
are unchanged. axe found nothing in any of the six retaken states.

**axe** (WCAG 2.2 A/AA tags plus `target-size`): 0 on every desktop shot.
On some phone states `target-size` flags a control partly under the sticky
status bar at that scroll position (*Remove BM*, a network's switch); it
depends on where the page is scrolled, not on this change.
