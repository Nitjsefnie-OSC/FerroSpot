// *Layout options* in the dashboard's edit toolbar (#426 part B6, docs/ux.md
// "Dashboard"): export this layout as a file. A popover under the button on
// the desktop, the bottom sheet on phones and tablets.
import { useCallback, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react'
import { t } from '../i18n/index.ts'
import Icon from '../icons.tsx'
import { useHealth } from '../queries.ts'
import Sheet from '../Sheet.tsx'
import { exportText, fileName } from './layoutFile.ts'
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

/** The options themselves; the build version is read only while they show. */
function Options({ onExport }: { onExport: (version: string) => void }) {
  const health = useHealth()
  const version = health.state === 'ok' ? health.data.version : ''
  return (
    <>
      <h2 className="dash-options-heading">{t('dashboard.options.yours')}</h2>
      <button type="button" className="button ghost" onClick={() => onExport(version)}>
        {t('dashboard.options.export')}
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
 * tablets). `tell` says what happened in the toolbar's status line. */
export function LayoutOptions({ sheet, tell }: { sheet: boolean; tell: (text: string) => void }) {
  const [open, setOpen] = useState(false)
  const opener = useRef<HTMLButtonElement>(null)
  const close = useCallback(() => setOpen(false), [])
  const onExport = (version: string) => {
    const now = new Date()
    const name = fileName(now)
    download(name, exportText(currentLayout(), version, now))
    close()
    opener.current?.focus()
    tell(t('dashboard.options.exported', { file: name }))
  }
  const options = <Options onExport={onExport} />
  return (
    <div className="dash-options-wrap">
      <button type="button" className="button ghost" ref={opener} aria-expanded={open} onClick={() => setOpen(!open)}>
        {t('dashboard.options.button')}
        <Icon name="down" />
      </button>
      {open &&
        (sheet ? (
          <Sheet title={t('dashboard.options.button')} onClose={close} testId="layout-options">
            <div className="dash-options-sheet">{options}</div>
          </Sheet>
        ) : (
          <Popover opener={opener} onClose={close}>
            {options}
          </Popover>
        ))}
    </div>
  )
}
