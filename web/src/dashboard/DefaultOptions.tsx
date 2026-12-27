// *This hotspot's default* in *Layout options*, for admins (#426 part B6,
// docs/ux.md "Dashboard"): where the default comes from, *Export the
// default*, *Use as the default…* and *Reset the default…*, and the
// confirmation each change asks for.
import { useEffect, useId, useRef, useState } from 'react'
import { useModal } from '../dialog.ts'
import { t } from '../i18n/index.ts'
import { tRich } from '../i18n/rich.tsx'
import { readDefault, type DefaultNow } from './layoutDefault.ts'
import type { LayoutDoc } from './layoutSync.ts'

/** What the confirmation is for. */
export type DefaultChange = 'set' | 'reset'

const SOURCES = { here: 'dashboard.default.sourceHere', file: 'dashboard.default.sourceFile', builtIn: 'dashboard.default.sourceBuiltIn' } as const

/** *Current default: …* (B6-28): the config file's path in the code font,
 * and a word when its file isn't used. */
function Source({ now, onHealth }: { now: DefaultNow; onHealth: () => void }) {
  if (now.source === 'builtIn' && now.path !== undefined && !now.fileUsable) {
    const link = (
      <button type="button" className="dash-options-link" onClick={onHealth}>
        {t('dashboard.default.healthLink')}
      </button>
    )
    return <p className="dash-options-source">{tRich('dashboard.default.sourceFileBad', { health: link })}</p>
  }
  return (
    <p className="dash-options-source">
      {t('dashboard.default.source', { source: t(SOURCES[now.source]) })}
      {now.source === 'file' && (
        <>
          {' '}
          <code dir="ltr">{now.path}</code>
        </>
      )}
    </p>
  )
}

/** The group; it reads the default as it opens, so viewers pay nothing.
 * Until the answer comes (or offline), it shows the heading only.
 * `onAsk`'s `toFile`: a reset goes back to the config file's layout. */
export function DefaultOptions({
  onExport,
  onAsk,
  onHealth,
  onImport,
}: {
  onExport: (doc: LayoutDoc | null) => void
  onAsk: (change: DefaultChange, toFile: boolean) => void
  onHealth: () => void
  /** The default is enforced (B6-36): *Import into the default…* instead of
   * *Use as the default…*, since the edits already are the default. */
  onImport?: () => void
}) {
  const [now, setNow] = useState<DefaultNow | null>(null)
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
          <Source now={now} onHealth={onHealth} />
          <button type="button" className="button ghost" onClick={() => onExport(now.doc)}>
            {t('dashboard.default.export')}
          </button>
          {onImport ? (
            <button type="button" className="button ghost" onClick={onImport}>
              {t('dashboard.default.import')}
            </button>
          ) : (
            <button type="button" className="button ghost" onClick={() => onAsk('set', now.fileUsable)}>
              {t('dashboard.default.set')}
            </button>
          )}
          {now.source === 'here' && (
            <button type="button" className="button ghost" onClick={() => onAsk('reset', now.fileUsable)}>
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
export function DefaultConfirm({
  change,
  toFile,
  onCancel,
  onConfirm,
}: {
  change: DefaultChange
  /** A reset goes back to the config file's layout (B6-23). */
  toFile: boolean
  onCancel: () => void
  onConfirm: () => void
}) {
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
          {set
            ? t('dashboard.default.setBody')
            : `${t(toFile ? 'dashboard.default.resetBodyFile' : 'dashboard.default.resetBodyBuiltIn')} ${t('dashboard.default.resetBodyWho')}`}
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
