// The M17 MQTT evaluation tile's requests (#819, `links/m17/mqtt.rs`):
// m17-gateway's MQTT link commands, sent by the hotspot one at a time.
// Only while the hotspot runs the evaluation (`FSP_M17_MQTT_COMMANDS=1`);
// otherwise the routes answer 404 and the tile isn't shown.
import { withBase } from '../base.ts'
import { CSRF_HEADER, csrfToken } from '../auth/session.ts'
import { noAnswer, requestFailed } from '../httpError.ts'
import { t } from '../i18n/index.ts'

export const MQTT_PATH = '/api/v1/links/m17/mqtt'
export const MQTT_REFLECTORS_PATH = `${MQTT_PATH}/reflectors`

/**
 * What became of one command (`mqtt::Outcome`). The hotspot sends each
 * command with a fresh `#<id>` and takes only the answer carrying it, so
 * `answered` is the answer to this command, never another controller's;
 * `unknown` means none came in time.
 */
export type MqttOutcome =
  | {
      state: 'answered'
      command: string
      id: string
      ok: boolean
      result?: unknown
      error?: { code?: string; message?: string }
    }
  | {
      state: 'unknown'
      command: string
      id: string
      reason: 'timeout'
    }

export type MqttReply =
  | { kind: 'outcome'; outcome: MqttOutcome }
  /** The evaluation is off here, or nobody is signed in. */
  | { kind: 'off' }
  /** Refused before anything was sent; `retryAfter` (s) for a change too soon. */
  | { kind: 'refused'; message: string; retryAfter?: number }

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null

/** Read one reply of the MQTT routes. */
export async function readReply(path: string, res: Response): Promise<MqttReply> {
  if (res.status === 404 || res.status === 401 || res.status === 403) return { kind: 'off' }
  let data: unknown
  try {
    data = await res.json()
  } catch {
    data = undefined
  }
  if (res.ok && isObj(data) && (data.state === 'answered' || data.state === 'unknown') && typeof data.command === 'string' && typeof data.id === 'string') {
    return { kind: 'outcome', outcome: data as MqttOutcome }
  }
  const retryAfter = res.status === 429 && isObj(data) && typeof data.retry_after === 'number' ? data.retry_after : undefined
  const message = isObj(data) && typeof data.error === 'string' ? data.error : requestFailed(path, res.status, { reply: data })
  return { kind: 'refused', message, retryAfter }
}

async function call(path: string, init?: RequestInit): Promise<MqttReply> {
  try {
    return await readReply(
      path,
      await fetch(withBase(path), {
        headers: { Accept: 'application/json' },
        ...init,
      }),
    )
  } catch {
    return { kind: 'refused', message: noAnswer() }
  }
}

export const mqttStatus = () => call(MQTT_PATH)

export const mqttReflectors = (q: string) => call(`${MQTT_REFLECTORS_PATH}?q=${encodeURIComponent(q.trim())}`)

export type MqttChange = { action: 'link'; reflector: string; module: string } | { action: 'unlink' }

export function mqttChange(change: MqttChange): Promise<MqttReply> {
  const headers: Record<string, string> = {
    'Content-Type': 'application/json',
    Accept: 'application/json',
  }
  const csrf = csrfToken()
  if (csrf) headers[CSRF_HEADER] = csrf
  return call(MQTT_PATH, {
    method: 'POST',
    headers,
    body: JSON.stringify(change),
  })
}

/** The least time between two link changes from the tile (`mqtt::MIN_CHANGE_GAP`). */
export const MQTT_CHANGE_GAP_S = 10

/** One line about `outcome`, in the tile's own words. */
export function outcomeText(outcome: MqttOutcome): string {
  const command = outcome.command
  if (outcome.state === 'unknown') return t('links.m17mqtt.unknown', { command, reason: outcome.reason })
  if (outcome.ok) return t('links.m17mqtt.ok', { command })
  return t('links.m17mqtt.refused', { command, code: outcome.error?.code ?? 'error', message: outcome.error?.message ?? '' })
}

/** The reflector names in a `reflectors` answer. */
export function reflectorNames(outcome: MqttOutcome): string[] {
  if (outcome.state !== 'answered' || !outcome.ok || !isObj(outcome.result)) return []
  const list = outcome.result.reflectors
  return Array.isArray(list) ? list.flatMap((r) => (isObj(r) && typeof r.name === 'string' ? [r.name] : [])) : []
}
