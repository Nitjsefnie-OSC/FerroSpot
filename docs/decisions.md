# FerroSpot: baseline decisions

Decisions 1–7 were decided with Derek on 2026-12-16; later decisions give their own date and who decided. Source brief: `OpenHotspot-Handoff.md` (OpenHotspot was the working title; the project is FerroSpot, repo `gx1400/FerroSpot`).

**Every decision is its own file in [`decisions/`](decisions/),** named `NNNN-slug.md`, so the folder listed by name is the index in number order. `node scripts/decisions.mjs` prints it as a table with the topics. Numbers never change, so "decision 81" anywhere in the project is [`decisions/0081-…`](decisions/0081-phone-and-tablet-dashboard-pages-by.md). Some numbers are missing on `main` while the PR that adds them is still open (#814).

## How to add a decision

1. Take the next number: `node scripts/decisions.mjs --check` prints it. Skip any number an open PR already holds (look for files added under `docs/decisions/` in the open PRs).
2. Add `docs/decisions/NNNN-slug.md`: four digits, then a few lowercase words from the topic joined by hyphens. Its first line is `# NNNN · Topic`, then `**Decision:** …` and `**Why:** …`, each a paragraph. Links are relative to `docs/decisions/` (so `../ux.md`, `../../AGENTS.md`).
3. To change a decision, edit its file. To replace one, add a new decision that says which one it amends or supersedes, and add a line to the old one pointing at it.

There's no table to edit, so two PRs that each add a decision don't conflict. The Lint job runs `node scripts/decisions.mjs --check` on every pull request (from `scripts/shell-tests.sh`). It refuses two files with one number, a file whose name and heading disagree or are malformed, and leftover merge conflict markers. If another PR merged your number first, renumber your file (its name and its heading) and any "decision N" mentions your PR added.

## Clean-room rules
- WPSD Palisade RE (`gx1400/hamradio_dashboard_re`): facts, workflows and features only. **No code reference.**
- WPSD classic (archive `/opt/data/work/archive/w0chp/WPSD-Dev`, GPLv2/v3): reference for sources, file formats and network APIs. Don't copy code.

## Facts gathered so far
- Classic WPSD does **not** fetch host files from their upstreams: `wpsd-hostfile-update` downloads one bundle (`wpsd-hostfiles.tar.bz2` + `hostfile-checksums`) from `https://hostfiles.w0chp.net`. The real upstream table has to be built and verified independently.
- Network APIs called directly by classic WPSD:
  - BrandMeister: `api.brandmeister.network` v1.0 + v2 (`wpsd-bmapi`)
  - TGIF: `tgif.network` sessions API (`wpsd-tgifapi`)
  - DAPNET: `hampager.de/api` (`wpsd-dapnetapi`)

## Baseline CI (to scaffold)
- Dependabot: cargo, npm (grouped), github-actions, docker.
- Lint: `cargo fmt --check`, `clippy -D warnings`, eslint/tsc, hadolint, shellcheck, actionlint.
- Tests: `cargo test`, frontend unit tests, required to merge.
- Supply chain: `cargo-deny` (advisories + licenses), `npm audit`, gitleaks, image vulnerability scan.
- Multi-arch image build (amd64, arm64, armv7).
