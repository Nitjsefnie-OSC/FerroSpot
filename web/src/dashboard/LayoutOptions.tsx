// *Layout options* in the dashboard's edit toolbar (#426 part B6, docs/ux.md
// "Dashboard"): export this layout as a file, and import one, with *Undo
// import*. A popover under the button on the desktop, the bottom sheet on
// phones and tablets.
import { useCallback, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { t } from '../i18n/index.ts'
import Icon from '../icons.tsx'
import { useHealth } from '../queries.ts'
import Sheet from '../Sheet.tsx'
import { exportText, fileName } from './layoutFile.ts'
import type { LayoutShare as Share } from './layoutShare.ts'
import { currentLayout } from './layoutSync.ts'

/** Download `text` as the file `name`. */
function download(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }))
  const a = document.createElement('a')
  a.href = url
  a.download = name
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 0)
}

const ERRORS = {
  notLayout: 'dashboard.import.notLayout',
  newer: 'dashboard.import.newer',
  damaged: 'dashboard.import.damaged',
} as const

/** The line under the toolbar after an import: *Undo import*, or the error. */
export function ImportResult({ share }: { share: Share }) {
  const { shown } = share
  return (
    <>
      {/* An alert is said as it appears. No text from the file. */}
      {shown?.error && (
        <p className="dash-note dash-alert" role="alert">
          {t(ERRORS[shown.error])}
        </p>
      )}
      {shown?.undo && (
        <p className="dash-note">
          {t('dashboard.import.done')}{' '}
          <button type="button" className="button ghost" ref={share.undoButton} onClick={share.undo}>
            {t('dashboard.import.undo')}
          </button>
        </p>
      )}
    </>
  )
}

/** The options themselves; the build version is read only while they show. */
function Options({ onExport, onImport }: { onExport: (version: string) => void; onImport: () => void }) {
  const health = useHealth()
  const version = health.state === 'ok' ? health.data.version : ''
  return (
    <>
      <h2 className="dash-options-heading">{t('dashboard.options.yours')}</h2>
      <button type="button" className="button ghost" onClick={() => onExport(version)}>
        {t('dashboard.options.export')}
      </button>
      <button type="button" className="button ghost" onClick={onImport}>
        {t('dashboard.options.import')}
      </button>
    </>
  )
}

/** A popover under `opener`: Escape or a click outside closes it. */
function Popover({ opener, onClose, children }: { opener: RefObject<HTMLButtonElement | null>; onClose: () => void; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    box.current?.querySelector('button')?.focus()
    const outside = (e: PointerEvent) => {
      const target = e.target as Node
      if (!box.current?.contains(target) && !opener.current?.contains(target)) onClose()
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [opener, onClose])
  return (
    <div
      ref={box}
      className="dash-options"
      role="dialog"
      aria-label={t('dashboard.options.button')}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.stopPropagation()
          onClose()
          opener.current?.focus()
        }
      }}
    >
      {children}
    </div>
  )
}

/** The *Layout options* button and what it opens (`sheet` on phones and
 * tablets). The file picker stays mounted, so it outlives the popover. */
export function LayoutOptions({ share, sheet, tell }: { share: Share; sheet: boolean; tell: (text: string) => void }) {
  const [open, setOpen] = useState(false)
  const picker = useRef<HTMLInputElement>(null)
  const close = useCallback(() => setOpen(false), [])
  const leave = () => {
    close()
    share.opener.current?.focus()
  }
  const onExport = (version: string) => {
    const now = new Date()
    const name = fileName(now)
    download(name, exportText(currentLayout(), version, now))
    leave()
    tell(t('dashboard.options.exported', { file: name }))
  }
  const onImport = () => {
    leave()
    picker.current?.click()
  }
  const options = <Options onExport={onExport} onImport={onImport} />
  return (
    <div className="dash-options-wrap">
      <button type="button" className="button ghost" ref={share.opener} aria-expanded={open} onClick={() => setOpen(!open)}>
        {t('dashboard.options.button')}
        <Icon name="down" />
      </button>
      {open &&
        (sheet ? (
          <Sheet title={t('dashboard.options.button')} onClose={close} testId="layout-options">
            <div className="dash-options-sheet">{options}</div>
          </Sheet>
        ) : (
          <Popover opener={share.opener} onClose={close}>
            {options}
          </Popover>
        ))}
      <input
        ref={picker}
        type="file"
        accept=".json,application/json"
        className="visually-hidden"
        tabIndex={-1}
        aria-hidden="true"
        data-testid="layout-import"
        onChange={(e) => {
          const file = e.currentTarget.files?.[0]
          e.currentTarget.value = ''
          if (file) void share.onFile(file)
        }}
      />
    </div>
  )
}
