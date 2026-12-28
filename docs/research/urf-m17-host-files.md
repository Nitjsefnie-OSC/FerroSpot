# Research: URF reflectors in the M17 list (#845 part A)

Findings for #845, 2026-12-27. Today the M17 host file and the M17 picker
take DVRef's `mrefd` list only, so a URF (urfd) reflector that serves M17 is
missing unless its owner also listed it under mrefd. This note covers what
the data holds, the name and port such a reflector needs, how to dedupe it
against mrefd, what the data says about urfd-ng, the other modes, how other
projects build their M17 lists, and a recommendation for the builds and for
fs-ux's #844 criteria. Nothing here is code.

**Data used.** One fetch of the URL FerroSpot's config already uses,
`https://hostfiles.nz0p.com/reflectors.json`
(`crates/ferrospot-config/src/model.rs:331`), on 2026-12-27 with a generic
`User-Agent`, within the site's rules ([host files](../hostfiles.md#reflector-lists-dvref-through-project-hosting)).
Its `generated_at` is 2026-12-27T22:33:38Z (M17 191 records, URF 165). No
request went to DVRef (decision 87). Every count below is from that copy
unless a row says otherwise. Upstream sources were read on GitHub at the
commits named, for facts only (clean room): no code is copied here.
FerroSpot's own line references are to `main` at `049230bd` (2026-12-28).

## Summary

- **70 of 165 URF records list `M17`** in `enabled_modes`. **22** of them
  share an address with an mrefd record on port 17000, **1** more on another
  port. **48 are missing** from the M17 list today.
- **Name:** `URF` + the 3-character designator (`URF018`). urfd and urfd-ng
  require exactly that callsign, m17-gateway and M17Gateway accept it, and
  the M17 project's, RefCheck's and n7tae's host files all use it.
- **Port:** DVRef gives none for URF. 17000 is urfd's default and what the
  M17 project assumes; at least two reflectors ran on 17017 early in 2026
  (Ham-DHT).
- **Modules:** the per-module `mode` is a hint, not a guarantee. 18 of the
  70 list no modules, and `All` appears on 33 URFs that don't list M17.
- **urfd-ng:** DVRef's records have no field that tells it from urfd. The
  data can't distinguish them.
- **YSF, P25, NXDN:** nearly every URF that lists them is already in that
  mode's list by address (103/105, 62/62, 63/64). Don't add them. **DMR:**
  no host file to add to.

## The data

### Record shapes

DVRef's `urfd` records, as captured in dvHostFileGeneration's fixture
(`tests/fixtures/dvref/urf.json` at
[`56aa531`](https://github.com/gx1400/dvHostFileGeneration/tree/56aa5312e84104f876206f41ce62434c95f7ab7c),
the commit FerroSpot pins in `crates/ferrospot/Cargo.toml:25`), and what
reaches `reflectors.json`:

| DVRef `urfd` field | In `reflectors.json` | Notes |
|---|---|---|
| `designator` | `designator` | 3 characters in all 165 records |
| `name`, `description`, `country`, `url`, `sponsor`, `network_type` | same | `name` is free text |
| `dns`, `ipv4`, `ipv6` | same | all 165 have `ipv4`, 21 `ipv6` (10 of the 70 M17 ones), 116 `dns` |
| `enabled_modes` | `modes` | renamed by the generator (`src/dvref.rs:297`) |
| `modules[]`: `module`, `mode`, `description`, `transcode` | same, `slug` dropped | `mode` is `All` or one protocol (`src/model.rs:127-132`) |
| none | `port` absent | URF is the one reflector list with no port (`src/dvref.rs:67-69`, `src/model.rs:95`) |
| `slug`, `ip_source`, `dns_cache_updated_at` | dropped | `src/dvref.rs:88-93` |

The mrefd records carry `port` (required), `modules` as letters and
`encrypted` as a list of letters (`src/dvref.rs:103`, `209-232`). The
generator reports any field it doesn't know as drift (`src/dvref.rs:5-6`),
so a new upstream field, a software name for one, would show in its build
report (we didn't see a build report for this copy).

### Counts (snapshot of 2026-12-27T22:33:38Z)

| What | Count |
|---|---|
| URF records | 165 |
| ... listing `M17` in `modes` | **70** |
| ... of those, sharing an address with an mrefd record on port 17000 | **22** |
| ... sharing an address with an mrefd record on any port | 23 (URF162 matches M17-162 on 17002) |
| ... with the same designator as an mrefd record (any address) | 23 |
| ... with the same name as the mrefd record (case aside) | 5 |
| ... missing from the M17 list (no address match on 17000) | **48** |
| URF records **not** listing M17 that share an address with an mrefd record | 14 |

Matching by address works. Matching by name doesn't: only 5 of the 23
address matches have the same name in both lists (`REF018` vs no name,
`XLX070` vs no name, ...). The designator usually agrees, but not always:
URF513 is at the address of M17-555, URFWAW at that of M17-512, and URF097
and URF517 share a designator with an mrefd record at another address.

One conflict the data can't resolve: URFTRK and URFTUR have the same
address, and so do M17-TRK (port 17000) and M17-TUR (port 17001). One
address and port can serve one reflector only. It has no effect on the list
today: both URFs drop out against M17-TRK on 17000, and no two of the 48 URFs
to add share an address (fs-analyst's check on #845, snapshot of
2026-12-28T07:05:29Z, which also counts 192 mrefd records against 191 here).

The 14 non-M17 URFs at an mrefd address (007, 025, 026, 079, 091, 177, 247,
744, 820, 914, JSS, NC4, NCV, YAI) may be a separate mrefd on the same host
or a URF whose `enabled_modes` leaves M17 out. The data doesn't say which;
the mrefd record covers them either way.

### Per-module modes

| Among the 70 M17 URFs | Count |
|---|---|
| no modules listed | 18 |
| at least one `All` module | 46 |
| at least one `M17` module | 16 |
| modules listed, but none `All` or `M17` (070, 105: D-Star only) | 2 |
| `All` modules / of them `transcode: true` | 86 / 84 |
| `M17` modules / of them `transcode: true` | 16 / 1 |

Across all 165 URFs, 33 that don't list M17 have `All` modules, and URFALD
has an `M17` module without M17 in `enabled_modes`. So `All` means "every
mode the reflector runs" (it nearly always comes with `transcode`), not
"M17". The module list is also often a subset of what runs: Ham-DHT, where a
reflector publishes its running configuration, showed URF306 with modules A
to Z in January 2026 (mspot's `config/M17Hosts.txt` at
[`56813d5`](https://github.com/n7tae/mspot/blob/56813d5eba7482e68badb4a34e50c851e2106435/config/M17Hosts.txt)),
while DVRef lists none for it today.

**Conclusion:** within a URF that lists M17, modules whose `mode` is `All`
or `M17` are the best guess; for the 20 others the data names no M17
module, and the picker should say the modules aren't known rather than
offer none.

## The M17 name of a URF reflector

| Source | Rule |
|---|---|
| urfd, [`n7tae/urfd`](https://github.com/n7tae/urfd/tree/bd0c114e43adc3df4c17823bc5693328425d0450) `bd0c114` | `[Names] Callsign` must be `URF` and 3 of `A-Z`, `0-9`, "NO EXCEPTIONS" (`config/urfd.ini:6`); urfd refuses to start otherwise (`reflector/Configure.cpp:510-516`). M17 port: `[M17] Port`, default 17000, 1024-65535 (`config/urfd.ini:72-73`, `reflector/Configure.cpp:371`) |
| urfd's M17 side | A link request carries the client's callsign and a module only (`reflector/M17Protocol.cpp:316-326`); the module of a stream is read from its destination address (`reflector/M17Packet.cpp:28`, `42-44`). We found no check that a client names the reflector `URFxxx`, so the name matters to the client, not to urfd (read in the source, not tried on air) |
| urfd-ng, [`jcmerg/urfd-ng`](https://github.com/jcmerg/urfd-ng/tree/a4515134e197793c61d581d23b5d9ab47be856ad) `a451513` | Same rule, `URF` and three letters or digits (`config/urfd.ini:11`); M17 on UDP 17000 by default (`README.md:183`) |
| m17-gateway, [`jancona/m17`](https://github.com/jancona/m17/tree/7dbe80e78df780b393d34ea53c17840bb2521cdf) `7dbe80e` (pinned as `upstream/m17`) | Host file lines are `NAME ADDRESS PORT`, address IPv4, IPv6 or a hostname (`inet/hostfile.go:20-24`). The configured name with its module must be a reflector name: a letter, then 5 or 6 letters, digits or `-`, within 9 characters with the module; its own doc comment gives `URF987  A` as an example (`encoding.go:13`, `122-130`; `inet/client.go:121-127`) |
| m17-gateway, legacy reflectors | It treats "all urfd" as legacy: they forward only streams addressed to their reflector and module and support neither PARROT nor packet mode (`inet/client.go:459-465`) |
| M17Gateway, [`g4klx/M17Gateway`](https://github.com/g4klx/M17Gateway/tree/c72b989248b14005215469aa24eccc120b46efaa) `c72b989` (not pinned here) | Names are padded or cut to 7 characters (`Reflectors.cpp:69`, `106`, `139-142`; `M17_CALLSIGN_LENGTH` 9 in `M17Defines.h:22`), so `URF018` (6) fits |
| FerroSpot | Its own list takes a name of 6 or 7 characters, an upper-case letter first (`crates/ferrospot-config/src/own_hosts.rs:165-178`); the downloaded list, 1 to 16 upper-case letters, digits, `-` or `_` (`crates/ferrospot-config/src/m17.rs:92-98`) |

All 70 M17 URF designators are 3 upper-case letters or digits, so `URF` +
designator is 6 characters and passes every rule above. **There is no
`M17-` prefix question:** urfd's own callsign is `URFxxx`, and every host
file that lists URFs writes `URFxxx` (see the [survey](#survey)). The
prefix also keeps `URF018` apart from `M17-018`, a different listing of
possibly the same server.

## Dedupe

The URF list has no port, so the match is the URF's IPv4 or IPv6 address
against an mrefd record's address with port 17000. With mrefd winning,
22 URFs drop out and 48 are added (2026-12-27).

Points for the builds:

- **Address, not name or designator.** Names rarely agree (5 of 23);
  designators can belong to another server (URF097, URF517).
- **Both IPv4 and IPv6.** dvhostfiles writes IPv4 when there is one, else
  IPv6 (`src/render.rs:205`), but a match should look at both.
- **Two URFs at one address** (TRK, TUR) map to one `address:17000`. Keep
  the first and log the second, as for any duplicate.
- **The mrefd name hides what the reflector is.** If a URF's M17 side is on
  17000, as assumed, the mrefd record at that address and port is the same
  server listed twice (only one program can hold the port). m17-gateway treats urfd as legacy (above), so a picker that shows
  `M17-018` as plain M17 is slightly wrong. The picker can still say
  "URF, multi-mode" for an mrefd entry that has a URF twin (open question 2).

## urfd-ng

- **How DVRef lists it:** not visible in the data. Neither the raw `urfd`
  records (fixture fields above) nor `reflectors.json` carry a software,
  version or variant field.
  urfd-ng keeps urfd's callsign rule and ports, so an urfd-ng reflector
  registered with DVRef would look like any other URF record.
- **Whether a field tells it apart: no.** One record's free-text name says
  "URFD NG" (URFNA9); a name is not evidence, and none of the other fields
  differ in kind.
- **Not checked:** DVRef's own pages, which may show more, refuse automated
  fetches ([host files](../hostfiles.md#reflector-lists-dvref-through-project-hosting)).
  Ham-DHT publishes a version string per reflector (`3.1.4-dht`,
  `2.8.6-dht` in mspot's file); whether one of them means urfd-ng is
  **unverified**.
- **What it changes:** nothing for the host file. Name, port and the M17
  protocol are the same. Whether urfd-ng answers m17-gateway's PARROT probe
  (and so isn't "legacy") is **unverified**.

## Other modes

What FerroSpot renders today: `YSFHosts.json`, `P25Hosts.json`,
`NXDNHosts.json` and `M17Hosts.txt` from `lists.ysf`, `p25`, `nxdn` and
`m17` only; `lists.urf` feeds the D-Star host files and the D-Star picker
(`crates/ferrospot/src/reflectors/render.rs:58-66`, `202-208`;
`crates/ferrospot-config/src/targets.rs:75-92`;
`crates/ferrospot-config/src/dstar_hosts.rs:5-8`).

| Mode | URFs listing it | Already in that mode's list by address | Missing | Recommendation |
|---|---|---|---|---|
| M17 | 70 | 22 (on 17000) | 48 | **Add** (below) |
| YSF | 105 | 103 | 2 (URF462, URF921) | **Don't add.** A URF's YSF side is almost always listed as a YSF reflector already, with its own name, ID and user count; a second entry would duplicate it under a made-up name |
| P25 | 62 | 62 | 0 | **Don't add** |
| NXDN | 64 | 63 | 1 (URF921) | **Don't add** |
| DMR | 113 | n/a | n/a | **Don't add.** There is no DMR host file: urfd's DMR side is an MMDVM network (`[MMDVM] Port` 62030, `config/urfd.ini:76`), which in FerroSpot is a DMR network entry, not a list line (`dmr-networks.toml`, #636) |

A YSF, P25 or NXDN picker could still show "URF, multi-mode" for an entry
whose address is a URF's. That's a label, not a new entry, and can wait.

## Survey

How other projects build M17 lists. Facts only, from the files and pages
named; no code copied.

| Project | Source | URFs? | Name, port | Dedupe with mrefd | Modules |
|---|---|---|---|---|---|
| **M17 project hostfiles**, [`M17-Project/hostfiles`](https://github.com/M17-Project/hostfiles) `8ae14d0` (2026-12-27) | DVRef v2 API with a token, every 4 hours, served on GitHub Pages; "Before November 2026 these files mirrored hostfiles.refcheck.radio" (`README.md`) | Yes: "URFD reflectors with `M17` in `enabled_modes`", 70 today, the same count as ours; also Vexillium (VEX) servers | `URF` + designator, port 17000 because "DVRef does not publish the URFD M17 port" (`scripts/build_hostfiles.py:24`) | **No:** only VEX is deduped by IP and port (`README.md`, `build_hostfiles.py:110`). `M17-018` and `URF018` both list `189.44.229.62 17000` | Text file: none. JSON: DVRef's records with a `source` field (`urfd`, ...) |
| **RefCheck.Radio** (W0CHP), <https://hostfiles.refcheck.radio/> | DVRef; "auto-generated every ~30 minutes" | Yes: its `M17Hosts.txt` of 2026-08-05, shipped in m17-gateway (`cmd/m17-gateway/packaging/M17Hosts.txt`), has 94 `M17-` and 16 `URF` lines | `URFxxx`, port 17000 on all 16 | Not checked | Text: none |
| **WPSD** | **Partly verified.** Its manual says the device takes a daily master file listing "every reflector/master that DVRef or its own network publishes" (<https://manual.wpsd.radio/advanced/hostfiles/>), and its example custom M17 name is `M17-XXX` (<https://manual.wpsd.radio/modes/m17/>). Whether URFs are in its M17 file isn't said. RefCheck says it is not for "software like WPSD, Pi-Star, Droidstar" at scale, new sign-ups are closed, and the M17 project says it shuts down on 2027-01-01 | Unverified | | | |
| **Pi-Star**, `HostFilesUpdate.sh` in [`AndyTaylorTweet/Pi-Star_Binaries_sbin`](https://github.com/AndyTaylorTweet/Pi-Star_Binaries_sbin/blob/3c736123b2b789595047fe5c6536c0e4fa9cc20c/HostFilesUpdate.sh) `3c73612` | `http://www.pistar.uk/downloads/M17_Hosts.txt` (line 119), whose header names DVRef's `mrefd` endpoint as its source | **No:** 191 `M17-` lines, no URF (read 2026-12-27) | `M17-xxx`, the DNS name where listed, tab-separated | n/a | None; a local `/root/M17Hosts.txt` is appended (lines 173-175) |
| **M17Gateway** (g4klx) | `M17HostsUpdate.sh` downloads RefCheck's `M17Hosts.txt` (line 41) | Whatever RefCheck lists | 7-character names | n/a | None |
| **m17-gateway** (jancona) | Ships a copy of RefCheck's file (above); FerroSpot replaces it with its own | Yes, in the shipped copy | `URFxxx` accepted | n/a | None in the file |
| **make-m17-host-file** (n7tae), [`n7tae/ham-dht-tools`](https://github.com/n7tae/ham-dht-tools) `977e5d9` | A JSON host file (its README's example: the M17 project's `M17Hosts.json`) merged with what reflectors publish on Ham-DHT (`README.md:59-69`) | Yes: mspot's copy (January 2026, from RefCheck's JSON) has 132 `M17-` and 68 `URF` lines, 27 of the URFs from Ham-DHT | `URFxxx`; port per reflector: URF718 and URFBAT on **17017** from Ham-DHT | Not stated | Per reflector: configured modules and "special" modules (encrypted for M17, "fully transcoded" for URF), and the version for Ham-DHT entries |
| **QSO One** | **Partly verified.** The App Store listing names URF under D-STAR (<https://apps.apple.com/us/app/qso-one/id6826741189>); the M17 features page mentions a "reflector directory" with no source (<https://qso1.net/features>) | Unverified for M17 | | | |

The usual practice is to add M17 URFs as `URFxxx` on 17000 without
deduping. The M17 project's file is DVRef-based, needs a token and has
no license problem, which makes it a useful cross-check for our counts.
FerroSpot keeps its own generator (decision 87).

## dvHostFileGeneration today

At `56aa531` (the commit FerroSpot pins):

- `m17_hosts_txt` renders `M17Hosts.txt` from `lists.m17` only
  (`src/render.rs:187-188`); `lists.urf` is not read for M17.
- A line is `M17-<designator> <address> <port>`. The designator must be 1
  to 3 ASCII letters or digits, the address is IPv4, else IPv6 (`dns` is
  never written), and a record without a port is skipped
  (`src/render.rs:204-213`). A URF record would fail the port check
  as is.
- Every line stays within 98 bytes for M17Gateway's `fgets`
  (`src/render.rs:173-175`, `224-226`).
- The URF list's records keep `modes` and per-module `mode` and
  `transcode`, so a renderer has what it needs.

FerroSpot does the same: `M17Hosts.txt` through `dvhostfiles` from
`lists.m17` (`crates/ferrospot/src/reflectors/render.rs:202-210`), and the
M17 picker from `lists.m17` only, named `M17-<designator>`
(`crates/ferrospot-config/src/targets.rs:94-116`). Link control checks a
name against the merged M17 list (`target()`, `crates/ferrospot/src/links/m17.rs:194-234`);
#820's module guard (`listed_modules()`, lines 236-250) uses the picker's
modules, and returns no list (so refuses no module) for your own entries and
for a reflector that lists none.

## Recommendation

For the generator (dvHostFileGeneration) and FerroSpot (render, picker, the
#820 guard):

1. **Include** every `lists.urf` record whose `modes` contains `M17` and that
   has an IPv4 or IPv6 address and a designator of 3 upper-case letters or
   digits.
2. **Name** `URF<designator>`. Never `M17-<designator>`: urfd's callsign is
   `URFxxx`, and the `M17-` name may belong to another server.
3. **Port 17000**, because DVRef gives none and it's urfd's and urfd-ng's
   default. Keep the port overridable per reflector through the operator's own
   list (`[hostfiles.own] m17`, which already takes `URF999 urf.example.org 17000`,
   `crates/ferrospot/src/links/tests.rs:1609`).
4. **Dedupe** by address: drop a URF whose IPv4 or IPv6 equals that of an
   mrefd record on port 17000. **mrefd wins.** Within the URF list, the first
   record for an `address:17000` wins. Log what was dropped.
5. **Order:** the mrefd records as today, then the URFs in list order, so
   existing names keep their place.
6. **Modules:** those whose `mode` is `All` or `M17`. When there are none (20
   of 70 today), send an empty list marked "not listed", not all 26 letters.
   Keep `transcode` per module for the picker.
7. **Type:** each picker entry gets a type, `M17` or `URF, multi-mode`. Also
   for an mrefd entry with a URF twin at the same address (open question 2).
8. **Keep the credit and AUP as they are.** The URF data is the same DVRef
   data under CC BY 4.0; the "modified" note may add "URF reflectors that serve
   M17 added".
9. **Other modes:** no URF entries in YSF, P25, NXDN or DMR files.
10. **Tests:** the generator's URF fixture already has URF018 (M17, one `All`
    module, D-Star modules). Add an mrefd record at its address (the dedupe
    case, as in the live data), a URF with M17 and no modules, one with M17
    and only D-Star modules, a URF without M17 at an mrefd address, and two
    URFs at one address.

For **fs-ux's #844 criteria:**

- A URF reflector's modules come from a hint (`All`/`M17`), not a promise.
  The "Other module" entry and its warning have to work when the list is
  empty, which is the case for 20 of the 70 URFs.
- With one listed module the picker auto-selects it. For a URF that should
  still be easy to change, because the list can be a subset (URF306).
- Show `transcode` where it's true ("transcoded: you hear other modes"):
  84 of the 86 `All` modules of the M17 URFs have it.
- The type label "URF, multi-mode" beside the name, on phone and desktop, and
  read out by a screen reader with the name.
- An empty module list already refuses nothing on `main`: #820's
  `listed_modules()` returns no list for it (`crates/ferrospot/src/links/m17.rs:236-250`).
  Still open: treat a URF's list as *listed* rather than *confirmed* (#844
  item 6, Ham-DHT, later).
- On the Pi Zero 2 W (NFR-1) this is about 48 more entries in the picker data
  and `M17Hosts.txt` (about 240 in all): small, but the picker's search has
  to stay quick at that size.

## Open questions for the maintainer

1. **Port.** 17000 for every URF, accepting that a few run elsewhere (17017
   seen on Ham-DHT), or leave out URFs whose port isn't known? We suggest
   17000, plus the own-list override.
2. **mrefd entries with a URF twin** (22 today): keep `M17-xxx` as the only
   entry (mrefd wins, as proposed) and show "URF, multi-mode" on it, or keep
   the plain M17 label?
3. **Conflicting records** like URFTRK/URFTUR and M17-TRK/M17-TUR at one
   address: first wins and log, or leave both out? No effect on today's
   data (see Counts), so this only sets the rule for the future.
4. **Ham-DHT** as a second source for URF ports, modules and versions (and
   perhaps urfd-ng): a separate issue under #844 item 6?
5. **VEX** (Vexillium) servers, which the M17 project lists from DVRef: in
   scope for a later issue? Some VEX names (`VEX10418`, 8 characters) don't fit
   m17-gateway's reflector name rule.
