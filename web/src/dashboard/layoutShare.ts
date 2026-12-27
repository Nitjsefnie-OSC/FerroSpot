// What the edit toolbar's *Layout options* and its result line share (#426
// part B6): the last import's undo, or why nothing was imported, and where
// the focus goes.
import { useLayoutEffect, useRef, useState } from 'react'
import { t } from '../i18n/index.ts'
import { useStore } from '../store.ts'
import { MAX_FILE_BYTES, readLayoutFile, type ImportError } from './layoutFile.ts'
import { importLayout, layoutEdits, replaceLayout, type LayoutDoc } from './layoutSync.ts'

/** What the last import left: its undo, or why nothing was imported; shown
 * until the next edit (`at`, the edit count then) or *Done*. */
interface Result {
  undo?: LayoutDoc
  error?: ImportError
  at: number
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
  useLayoutEffect(() => {
    if (!focusUndo.current) return
    focusUndo.current = false
    undoButton.current?.focus()
  })
  const onFile = async (file: File) => {
    // Too big is refused before a byte of it is read.
    const read = readLayoutFile(file.size > MAX_FILE_BYTES ? '' : await file.text(), file.size)
    if ('error' in read) {
      setResult({ error: read.error, at: layoutEdits.get() })
      opener.current?.focus()
      return
    }
    const undo = importLayout(read.part)
    setResult({ undo, at: layoutEdits.get() })
    tell(t('dashboard.import.done'))
    focusUndo.current = true
  }
  const undo = () => {
    if (!result?.undo) return
    replaceLayout(result.undo)
    setResult(null)
    tell(t('dashboard.import.undone'))
    opener.current?.focus()
  }
  const shown = result !== null && result.at === edits ? result : null
  return { shown, opener, undoButton, onFile, undo }
}

export type LayoutShare = ReturnType<typeof useLayoutShare>
