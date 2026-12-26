// What the edit toolbar's *Layout options* and its result line share (#426
// part B6): the last import's undo, or why nothing was imported, why the
// hotspot's default didn't change, and where the focus goes.
import { useLayoutEffect, useRef, useState } from 'react'
import { t } from '../i18n/index.ts'
import { useStore } from '../store.ts'
import type { DefaultOutcome } from './layoutDefault.ts'
import { MAX_FILE_BYTES, readLayoutFile, type ImportError } from './layoutFile.ts'
import { importLayout, layoutEdits, layoutEnforced, replaceLayout, type LayoutDoc } from './layoutSync.ts'

/** What the last import left: its undo, or why nothing was imported; or
 * why the hotspot's default didn't change. Shown until the next edit (`at`,
 * the edit count then) or *Done*. */
interface Result {
  undo?: LayoutDoc
  error?: ImportError
  fault?: Exclude<DefaultOutcome, 'done'>
  at: number
  /** Counts the alerts, so the same words again are said again. */
  n?: number
}

export function useLayoutShare(editing: boolean, tell: (text: string) => void) {
  const [result, setResult] = useState<Result | null>(null)
  const [was, setWas] = useState(editing)
  if (was !== editing) {
    setWas(editing)
    setResult(null)
  }
  const edits = useStore(layoutEdits, (n) => n)
  const opener = useRef<HTMLButtonElement>(null)
  const undoButton = useRef<HTMLButtonElement>(null)
  const focusUndo = useRef(false)
  const alerts = useRef(0)
  useLayoutEffect(() => {
    if (!focusUndo.current) return
    focusUndo.current = false
    undoButton.current?.focus()
  })
  const onFile = async (file: File) => {
    // Too big is refused before a byte of it is read.
    const read = readLayoutFile(file.size > MAX_FILE_BYTES ? '' : await file.text(), file.size)
    if ('error' in read) {
      setResult({ error: read.error, at: layoutEdits.get(), n: ++alerts.current })
      opener.current?.focus()
      return
    }
    const undo = importLayout(read.part)
    setResult({ undo, at: layoutEdits.get() })
    tell(t(layoutEnforced.get() ? 'dashboard.import.doneEnforced' : 'dashboard.import.done'))
    focusUndo.current = true
  }
  const undo = () => {
    if (!result?.undo) return
    replaceLayout(result.undo)
    setResult(null)
    tell(t('dashboard.import.undone'))
    opener.current?.focus()
  }
  /** A change of the hotspot's default came back: said, or the alert. */
  const changed = (outcome: DefaultOutcome, done: string) => {
    if (outcome === 'done') {
      setResult(null)
      tell(done)
    } else setResult({ fault: outcome, at: layoutEdits.get(), n: ++alerts.current })
  }
  const shown = result !== null && result.at === edits ? result : null
  return { shown, opener, undoButton, onFile, undo, changed }
}

export type LayoutShare = ReturnType<typeof useLayoutShare>
