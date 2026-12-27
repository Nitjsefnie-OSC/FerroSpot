// This hotspot's default layout, for an admin (#426 part B6, docs/ux.md
// "Dashboard"): read it, set it to this account's layout, and reset it, so
// the built-in layout is the default again. `layout.rs` refuses anyone but
// an admin; the web app shows the controls to admins only.
import { getJson } from '../api.ts'
import { CSRF_HEADER, freshCsrfToken } from '../auth/session.ts'
import { withBase } from '../base.ts'
import { DEFAULT_LAYOUT_URL, decodeDoc, type LayoutDoc } from './layoutSync.ts'

/** Where the default comes from: set here, the config file's
 * (`[dashboard] default_layout`, #426 part B6b), or the built-in layout. */
export type DefaultSource = 'here' | 'file' | 'builtIn'

/** How a change of the default went (docs/ux.md B6-22). */
export type DefaultOutcome = 'done' | 'forbidden' | 'signIn' | 'failed'

/** The default now and where it comes from; `path`: the config file's,
 * when the key is set; `fileUsable`: whether that file is used (or would
 * be, after a reset). */
export interface DefaultNow {
  doc: LayoutDoc | null
  source: DefaultSource
  path?: string
  fileUsable: boolean
}

export const SOURCE_URL = '/api/v1/layout/default/source'

const SOURCES: Record<string, DefaultSource> = { here: 'here', file: 'file', built_in: 'builtIn' }

function decodeSource(v: unknown): Omit<DefaultNow, 'doc'> {
  const o = (v ?? {}) as { source?: unknown; path?: unknown; problem?: unknown }
  const source = typeof o.source === 'string' && Object.hasOwn(SOURCES, o.source) ? SOURCES[o.source] : undefined
  if (!source) throw new Error('not a layout source')
  const path = typeof o.path === 'string' ? o.path : undefined
  return { source, path, fileUsable: path !== undefined && o.problem == null }
}

/** The default now, and where it comes from (`layout.rs`). */
export async function readDefault(): Promise<DefaultNow> {
  const [doc, source] = await Promise.all([getJson(DEFAULT_LAYOUT_URL, decodeDoc), getJson(SOURCE_URL, decodeSource)])
  return { doc, ...source }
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
