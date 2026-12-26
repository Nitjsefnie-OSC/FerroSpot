// This hotspot's default layout, for an admin (#426 part B6, docs/ux.md
// "Dashboard"): read it, set it to this account's layout, and reset it, so
// the built-in layout is the default again. `layout.rs` refuses anyone but
// an admin; the web app shows the controls to admins only.
import { getJson } from '../api.ts'
import { CSRF_HEADER, freshCsrfToken } from '../auth/session.ts'
import { withBase } from '../base.ts'
import { DEFAULT_LAYOUT_URL, decodeDoc, type LayoutDoc } from './layoutSync.ts'

/** Where the default comes from: set here, or the built-in layout. (The
 * config file's, `[dashboard] default_layout`, comes with #426 part B6b.) */
export type DefaultSource = 'here' | 'builtIn'

/** How a change of the default went (docs/ux.md B6-22). */
export type DefaultOutcome = 'done' | 'forbidden' | 'signIn' | 'failed'

/** The default now, and where it comes from. */
export async function readDefault(): Promise<{ doc: LayoutDoc | null; source: DefaultSource }> {
  const doc = await getJson(DEFAULT_LAYOUT_URL, decodeDoc)
  return { doc, source: doc ? 'here' : 'builtIn' }
}

async function change(method: 'PUT' | 'DELETE', doc?: LayoutDoc): Promise<DefaultOutcome> {
  const headers: Record<string, string> = {}
  if (doc) headers['Content-Type'] = 'application/json'
  const csrf = await freshCsrfToken()
  if (csrf) headers[CSRF_HEADER] = csrf
  let res: Response
  try {
    res = await fetch(withBase(DEFAULT_LAYOUT_URL), { method, headers, body: doc && JSON.stringify(doc) })
  } catch {
    return 'failed'
  }
  if (res.ok) return 'done'
  if (res.status === 401) return 'signIn'
  if (res.status === 403) return 'forbidden'
  return 'failed'
}

/** *Use as the default…*: `doc` (every device class and the folds) becomes
 * the layout everyone without their own sees. */
export const setDefault = (doc: LayoutDoc) => change('PUT', { ...doc, version: 2 })

/** *Reset the default…*: the one set here goes. */
export const resetDefault = () => change('DELETE')
