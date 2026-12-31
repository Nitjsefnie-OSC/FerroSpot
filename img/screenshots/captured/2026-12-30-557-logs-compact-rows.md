Taken for #557 (compact Logs rows on a phone) on 2026-12-30 from
`vite build --mode demo` of `fix/logs-compact-rows`, Playwright 1.66
(Chromium, the pinned image, `--disable-dev-shm-usage`), reduced motion,
signed in, UTC, clock 2026-12-23 12:00:20Z (a call on air, as the earlier
takes), demo notice shown, 390×844 at 2× with touch, the page as it opens
(not scrolled).

Retaken: `logs-mobile` (dark) and `logs-mobile-light`. Each row now starts
with the time, service and level, and the message follows on the same line.
The row is cut with an ellipsis after two lines, about 48 px, where it was a
meta line plus three message lines, about 92 px. So the box shows twice as
many lines.

Not retaken: the desktop Logs images (`logs-desktop`, `logs-dark-desktop`,
`logs-filtered-desktop`, `logs-download-tip-desktop-*`): rows at 600 px and
wider don't change. axe (WCAG 2.x A/AA, 2.2 AA) found nothing in either
state.
