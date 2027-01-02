import { useEffect, useLayoutEffect, useRef, type RefObject } from 'react'

/** Calls `onGone` when the element leaves the page with the focus on or in
 * it, so that the focus can be handed on (#872). The element in `ref` has
 * to be the same one for as long as the component is there. */
export function useGone(ref: RefObject<HTMLElement | null>, onGone: (() => void) | undefined) {
  const gone = useRef(onGone)
  useEffect(() => {
    gone.current = onGone
  })
  useLayoutEffect(() => {
    const el = ref.current
    // Still in the page here: React removes it after this.
    return () => {
      if (el?.contains(document.activeElement)) gone.current?.()
    }
  }, [ref])
}
