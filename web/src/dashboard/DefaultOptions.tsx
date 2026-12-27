// *This hotspot's default* in *Layout options*, for admins (#426 part B6,
// docs/ux.md "Dashboard"): where the default comes from, *Export the
// default*, *Use as the default…* and *Reset the default…*, and the
// confirmation each change asks for.
import { useEffect, useId, useRef, useState } from 'react'
import { useModal } from '../dialog.ts'
import { t } from '../i18n/index.ts'
import { readDefault, type DefaultSource } from './layoutDefault.ts'
import type { LayoutDoc } from './layoutSync.ts'

/** What the confirmation is for. */
export type DefaultChange = 'set' | 'reset'

const SOURCES = { here: 'dashboard.default.sourceHere', builtIn: 'dashboard.default.sourceBuiltIn' } as const

/** The group; it reads the default as it opens, so viewers pay nothing.
 * Until the answer comes (or offline), it shows the heading only. */
export function DefaultOptions({ onExport, onAsk }: { onExport: (doc: LayoutDoc | null) => void; onAsk: (change: DefaultChange) => void }) {
  const [now, setNow] = useState<{ doc: LayoutDoc | null; source: DefaultSource } | null>(null)
  useEffect(() => {
    let live = true
    readDefault().then(
      (d) => live && setNow(d),
      () => {},
    )
    return () => {
      live = false
    }
  }, [])
  return (
    <>
      <h2 className="dash-options-heading">{t('dashboard.default.heading')}</h2>
      {now && (
        <>
          <p className="dash-options-source">{t('dashboard.default.source', { source: t(SOURCES[now.source]) })}</p>
          <button type="button" className="button ghost" onClick={() => onExport(now.doc)}>
            {t('dashboard.default.export')}
          </button>
          <button type="button" className="button ghost" onClick={() => onAsk('set')}>
            {t('dashboard.default.set')}
          </button>
          {now.source === 'here' && (
            <button type="button" className="button ghost" onClick={() => onAsk('reset')}>
              {t('dashboard.default.reset')}
            </button>
          )}
        </>
      )}
    </>
  )
}

/** The alert dialog before a change; the focus starts on *Cancel*.
 * `onCancel` must be stable: Escape and the backdrop call it. */
export function DefaultConfirm({ change, onCancel, onConfirm }: { change: DefaultChange; onCancel: () => void; onConfirm: () => void }) {
  const box = useRef<HTMLDivElement>(null)
  const cancel = useRef<HTMLButtonElement>(null)
  const title = useId()
  const body = useId()
  useModal(box, onCancel, cancel)
  const set = change === 'set'
  return (
    <div className="overlay dash-confirm-overlay" onClick={onCancel}>
      <div
        ref={box}
        className="dash-confirm"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby={title}
        aria-describedby={body}
        data-testid="default-confirm"
        onClick={(ev) => ev.stopPropagation()}
      >
        <h2 id={title}>{t(set ? 'dashboard.default.setTitle' : 'dashboard.default.resetTitle')}</h2>
        <p id={body}>
          {set ? t('dashboard.default.setBody') : `${t('dashboard.default.resetBodyBuiltIn')} ${t('dashboard.default.resetBodyWho')}`}
        </p>
        <div className="dash-confirm-actions">
          <button type="button" className="button primary" onClick={onConfirm}>
            {t(set ? 'dashboard.default.setConfirm' : 'dashboard.default.resetConfirm')}
          </button>
          <button ref={cancel} type="button" className="button" onClick={onCancel}>
            {t('dashboard.default.cancel')}
          </button>
        </div>
      </div>
    </div>
  )
}
