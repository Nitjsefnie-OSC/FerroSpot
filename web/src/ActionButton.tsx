import { useImperativeHandle, useRef, type ButtonHTMLAttributes, type Ref } from 'react'
import { useGone } from './useGone.ts'

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
  /** Its action is running, or one that it has to wait for. */
  busy: boolean
  /** It leaves the page while it has the focus: hand the focus on here. */
  onGone?: () => void
  ref?: Ref<HTMLButtonElement>
}

/** A button whose action takes a while (#872). While `busy` it looks
 * disabled and does nothing, but it keeps the keyboard focus: a browser
 * drops the focus of a button that turns `disabled` onto the page. */
export default function ActionButton({ busy, onGone, onClick, ref, ...rest }: Props) {
  const button = useRef<HTMLButtonElement>(null)
  useImperativeHandle(ref, () => button.current!)
  useGone(button, onGone)
  return (
    <button
      {...rest}
      ref={button}
      aria-disabled={busy || undefined}
      onClick={(e) => {
        // Also keeps a form from being sent, with Enter in a field too.
        if (busy) e.preventDefault()
        else onClick?.(e)
      }}
    />
  )
}
