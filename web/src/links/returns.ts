// Where a link goes back to by itself (#610, docs/ux.md → Link control):
// the one line under a mode's current link, worked out from the provider's
// `returns` (the config as applied) and what is linked now. Pure, so every
// wording rule is table-tested. Only an event that lands somewhere else
// than the current link is said; when none does, there is no line.
import { listAnd } from '../format.ts'
import type { MessageKey } from '../i18n/index.ts'
import type { Returns } from './api.ts'

export interface ReturnsLine {
  key: MessageKey
  /** The default link, as the config writes it. */
  target?: string
  /** The quiet spell, in minutes. */
  minutes?: number
  /** The default link isn't in the reflector list: the warn tone. */
  missing?: boolean
  /** Whether *Keep after restart* is offered beside it. */
  keep: boolean
}

export const sameLink = (a: string | undefined, b: string | undefined) =>
  (a ?? '').trim().toUpperCase() === (b ?? '').trim().toUpperCase()

/** Whether `linked` is the default link. */
export const isDefault = (returns: Returns | undefined, linked: string | undefined): boolean =>
  !!linked && !!returns?.startup && returns.found !== false && sameLink(returns.startup, linked)

/** The line for `linked` (`undefined`: not linked), or `undefined` for none. */
export function returnsLine(returns: Returns | undefined, linked: string | undefined): ReturnsLine | undefined {
  if (!returns) return undefined
  const { startup: target, quiet } = returns
  const minutes = quiet?.minutes
  if (!target) {
    // Nothing to start on: only a link has somewhere else to go.
    if (!linked) return undefined
    return quiet ? { key: 'links.returns.unlinkOrQuiet', minutes, keep: true } : { key: 'links.returns.unlink', keep: true }
  }
  if (returns.found === false) {
    return linked ? { key: 'links.returns.startupMissing', target, missing: true, keep: true } : undefined
  }
  if (sameLink(target, linked)) return undefined
  if (returns.fixed) return { key: 'links.returns.fixed', target, keep: false }
  // Not linked: only the restart is sure to link it. YSFGateway's quiet
  // timer relinks an unlinked gateway only in some cases, and unlinking
  // changes nothing.
  if (!linked || !quiet) return { key: 'links.returns.restart', target, keep: !!linked }
  return { key: quiet.to === 'startup' ? 'links.returns.restartOrQuiet' : 'links.returns.restartThenUnlink', target, minutes, keep: true }
}

/** The programs a keep restarts, as a sentence names them (never
 * translated); an id this page doesn't know is said as it is. */
const SERVICES: Record<string, string> = {
  'mmdvm-host': 'MMDVM-Host',
  ysfgateway: 'YSFGateway',
  dstargateway: 'DStarGateway',
}

export const restartNames = (restarts: readonly string[]): string => listAnd(restarts.map((s) => SERVICES[s] ?? s))
