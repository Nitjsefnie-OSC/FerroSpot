// The key check line under a BrandMeister network's saved API key (#508, the
// field's `warning` in pages.ts, so it is in the field's description):
// Accepted, Refused, Can't be reached, Not checked yet, or Not used, each
// with its icon. Read from the shared `GET /api/v1/links` store without
// adding a request to the page's first load: asked for once the page has
// settled when nothing is known yet, after an apply, and, while the check is
// still to come, every `KEY_POLL_MS` for at most `KEY_POLL_MAX_MS`.
import { useEffect, useRef, useState } from 'react'
import { whenIdle } from '../../duck/idle.ts'
import { t } from '../../i18n/index.ts'
import { tRich } from '../../i18n/rich.tsx'
import { refreshLinks, useLinksSnapshot } from '../../links/store.ts'
import ToneIcon from '../../ToneIcon.tsx'
import type { WarningProps } from '../Fields.tsx'
import { KEY_CHECK_TONE, KEY_CHECK_WORDS, keyCheck } from './apiKey.ts'

/** How often a key waiting for its check is asked about. The hotspot checks
 * at most once a minute (`bm_api::MIN_GAP`), within 10 s. */
export const KEY_POLL_MS = 15_000
/** How long it is asked about: after that the line stays and the asking
 * stops (NFR-1). */
export const KEY_POLL_MAX_MS = 120_000

export default function ApiKeyStatus({ id, path, editor }: WarningProps) {
  const { providers } = useLinksSnapshot()
  const saved = editor.saved
  // An apply changes what was checked: what the store holds is about the
  // settings before it, until the list has been read again.
  const [fresh, setFresh] = useState(saved)
  const report = fresh === saved ? providers?.find((p) => p.mode === 'dmr')?.apiKey : undefined
  const check = keyCheck(saved, editor.draft, path, report)
  // Until the list has answered once there is nothing to say: no line, so
  // "not checked yet" is never said of a key that was. A failed request
  // isn't an answer. *Not used* needs no report, so it never waits.
  const known = providers !== undefined
  const asks = check !== undefined && check.state !== 'notUsed'
  // Once per page open, after it settles, whatever the store already holds:
  // a report from an earlier page may be old.
  const asked = useRef(false)
  const ask = asks && fresh === saved
  useEffect(() => {
    if (!ask || asked.current) return
    return whenIdle(() => {
      asked.current = true
      void refreshLinks()
    })
  }, [ask])
  useEffect(() => {
    if (fresh === saved) return
    let live = true
    void (asks ? refreshLinks() : Promise.resolve()).then(() => live && setFresh(saved))
    return () => {
      live = false
    }
  }, [fresh, saved, asks])
  const waiting = known && check?.state === 'notChecked'
  useEffect(() => {
    if (!waiting) return
    let left = KEY_POLL_MAX_MS / KEY_POLL_MS
    const timer = setInterval(() => {
      void refreshLinks()
      if (--left <= 0) clearInterval(timer)
    }, KEY_POLL_MS)
    return () => clearInterval(timer)
  }, [waiting, saved])
  // The answer to a check the page waited for is announced, once; what the
  // page opens with is not (WCAG 4.1.3).
  const [waited, setWaited] = useState(false)
  if (waiting && !waited) setWaited(true)
  if (!check || (!known && check.state !== 'notUsed')) return null
  return (
    <span className="cfg-keycheck" id={id} data-tone={KEY_CHECK_TONE[check.state]} role={waited ? 'status' : undefined}>
      <ToneIcon tone={KEY_CHECK_TONE[check.state]} />
      <span>
        {check.state !== 'notUsed'
          ? t(KEY_CHECK_WORDS[check.state])
          : tRich('settings.networks.apiKeyNotUsed', { name: <span translate="no">{check.name!}</span> })}
      </span>
    </span>
  )
}
