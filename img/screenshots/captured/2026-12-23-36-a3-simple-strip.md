Taken for #36 part A3 (the simple view's top strip: station, clock and
connection pill) on 2026-12-23, the same way as the part A2 images in
[`history.md`](history.md): `vite build --mode demo` of the branch
`hermes/36-simple-kiosk-strip`, Playwright 1.66 (Chromium, the pinned image,
`--disable-dev-shm-usage`), reduced motion, 1× pixels, the clock set to the
same demo moments. Retaken: `simple-active-800x480-dark`,
`simple-active-1280x720-light`, `simple-active-mobile-light`,
`simple-network-1920x1080-dark` and `simple-idle-800x480-light`. axe (WCAG
2.x A/AA plus best practice) found nothing on any of them, nor at 480×800,
320×740, 1024×600 and 2560×1080. Checked again on 2026-12-27 after merging
`main` (60b10071): the retaken images differ only in the running on-air
timer, so the committed ones stay.
