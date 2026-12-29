// A BrandMeister network's API key on Settings → Network logins (#508,
// decision 116): what its key check line says. The hotspot checks the key of
// the first enabled BrandMeister network while DMR is on (`bm_api::Settings`)
// and reports it in `GET /api/v1/links`, never the key itself.
import { isBrandMeister } from '../../dashboard/tiles.ts'
import type { KeyReport } from '../../links/api.ts'
import type { Tone } from '../../status.ts'
import { getIn, PLACEHOLDER } from '../model.ts'
import type { Key } from '../pages.ts'
import type { Path } from '../schema.ts'
import { isTable, type Doc } from '../toml.ts'

/** `notUsed`: a saved key on a later BrandMeister network, which the hotspot
 * never sends anywhere. */
export type KeyCheck = 'valid' | 'refused' | 'unreachable' | 'notChecked' | 'notUsed'

/** The line's words; `notUsed` takes the first network's name. */
export const KEY_CHECK_WORDS: Readonly<Record<Exclude<KeyCheck, 'notUsed'>, Key>> = {
  valid: 'settings.networks.apiKeyValid',
  refused: 'settings.networks.apiKeyRefused',
  unreachable: 'settings.networks.apiKeyUnreachable',
  notChecked: 'settings.networks.apiKeyNotChecked',
}

/** An icon per state, so the line never says it by colour alone. A working
 * key is quiet: only a problem takes the warning's colour (decision 104). */
export const KEY_CHECK_TONE: Readonly<Record<KeyCheck, Tone>> = {
  valid: 'ok',
  refused: 'warn',
  unreachable: 'warn',
  notChecked: 'pending',
  notUsed: 'pending',
}

const networks = (saved: Doc): unknown[] => (isTable(saved.dmr) && Array.isArray(saved.dmr.networks) ? saved.dmr.networks : [])
const checkable = (n: unknown): n is Doc => isTable(n) && n.enabled !== false && isBrandMeister(n.address)

/** What the key check line under the key at `path` (`dmr.networks[i].api_key`)
 * says, or `undefined` for none: only for a key that is saved and not being
 * changed or removed in the draft, on an enabled BrandMeister network while
 * DMR is on. The hotspot checks the first such network's key: a later one's
 * is `notUsed`, with the first one's `name`. A report about another network,
 * or none yet (a changed key waits for its check), is *Not checked yet*. */
export function keyCheck(saved: Doc, draft: Doc, path: Path, report?: KeyReport): { state: KeyCheck; name?: string } | undefined {
  if (getIn(saved, path) !== PLACEHOLDER || getIn(draft, path) !== PLACEHOLDER) return undefined
  const list = networks(saved)
  const at = path[path.length - 2] as number
  const own = list[at]
  // The draft's entry at this index must be the saved one: after a
  // *Remove <network>* the entries below move up (#508 review, round 1).
  const mine = isTable(draft.dmr) && Array.isArray(draft.dmr.networks) ? draft.dmr.networks[at] : undefined
  if (!isTable(mine) || !isTable(own) || mine.name !== own.name) return undefined
  if (!isTable(saved.dmr) || saved.dmr.enabled !== true || !checkable(own)) return undefined
  const first = list.find(checkable)!
  if (first !== own) return { state: 'notUsed', name: String(first.name) }
  if (!report || report.network !== own.name || report.status === 'not_set') return { state: 'notChecked' }
  return { state: report.status }
}
