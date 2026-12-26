// The M17 MQTT evaluation tile (#819): the same link, relink and unlink as
// the M17 tile's socket control, sent as m17-gateway's MQTT link commands
// (`m17Mqtt.ts`). Only on a hotspot running the evaluation, signed in. One
// command at a time, every button off while one waits; at least 10 s
// between link changes, since each one is announced on the air; an unclear
// answer reads the status again. What the hotspot is linked to comes from
// the live stream, so this tile and the M17 tile follow every change,
// whichever made it.
import { useEffect, useId, useState, type FormEvent } from 'react'
import { useSignedIn } from '../auth/session.ts'
import { feedSlice, useFeedSlice } from '../connection.ts'
import { t } from '../i18n/index.ts'
import { m17Target } from '../status.ts'
import { MQTT_CHANGE_GAP_S, mqttChange, mqttReflectors, mqttStatus, outcomeText, reflectorNames, type MqttChange, type MqttOutcome, type MqttReply } from './m17Mqtt.ts'
import { notLinked } from './m17.ts'

const FEED = feedSlice('m17_gateway')

/** The tile, or nothing where the evaluation is off. */
export default function M17MqttControl() {
  const signedIn = useSignedIn()
  const [on, setOn] = useState<boolean>()
  useEffect(() => {
    if (!signedIn) return
    let live = true
    void mqttStatus().then((r) => live && setOn(r.kind !== 'off'))
    return () => {
      live = false
    }
  }, [signedIn])
  if (!signedIn || !on) return null
  return (
    <section className="card networks-mode" aria-labelledby="networks-m17-mqtt" data-testid="networks-m17-mqtt" data-tile="m17-mqtt">
      <h2 id="networks-m17-mqtt">{t('links.m17mqtt.title')}</h2>
      <Controls />
    </section>
  )
}

function Controls() {
  const id = useId()
  const link = useFeedSlice(FEED).snapshot?.m17_gateway
  const [pending, setPending] = useState(false)
  const [line, setLine] = useState<string>()
  const [query, setQuery] = useState('')
  const [found, setFound] = useState<string[]>()
  const [reflector, setReflector] = useState('')
  const [module, setModule] = useState('')
  const [waitUntil, setWaitUntil] = useState(0)
  const [now, setNow] = useState(() => Date.now())
  const waitLeft = Math.ceil((waitUntil - now) / 1000)
  useEffect(() => {
    if (waitLeft <= 0) return
    const timer = setTimeout(() => setNow(Date.now()), 1000)
    return () => clearTimeout(timer)
  }, [waitLeft, now])

  /** Send one request; an unclear answer reads the status again. */
  const send = async (request: () => Promise<MqttReply>, change = false): Promise<MqttOutcome | undefined> => {
    setPending(true)
    const reply = await request()
    if (reply.kind === 'outcome' && reply.outcome.state === 'unknown') {
      // No telling what happened: ask m17-gateway where it is now.
      const first = outcomeText(reply.outcome)
      const again = await mqttStatus()
      setPending(false)
      const read = again.kind === 'outcome' && again.outcome.state === 'answered' && again.outcome.ok
      setLine(read ? `${first} ${t('links.m17mqtt.reread')}` : first)
      return undefined
    }
    setPending(false)
    if (reply.kind === 'refused') {
      setLine(reply.message)
      if (reply.retryAfter) setWaitUntil(Date.now() + reply.retryAfter * 1000)
      setNow(Date.now())
      return undefined
    }
    if (reply.kind === 'off') {
      setLine(t('links.m17mqtt.off'))
      return undefined
    }
    if (reply.outcome.state === 'answered') setLine(outcomeText(reply.outcome))
    if (change && reply.outcome.state === 'answered' && reply.outcome.ok) {
      setWaitUntil(Date.now() + MQTT_CHANGE_GAP_S * 1000)
      setNow(Date.now())
    }
    return reply.outcome
  }

  const search = async (e: FormEvent) => {
    e.preventDefault()
    const outcome = await send(() => mqttReflectors(query))
    if (outcome) setFound(reflectorNames(outcome).slice(0, 20))
  }
  const change = (body: MqttChange) => void send(() => mqttChange(body), true)
  const submit = (e: FormEvent) => {
    e.preventDefault()
    const r = reflector.trim().toUpperCase()
    const m = module.trim().toUpperCase()
    if (!/^[A-Z0-9_-]{1,16}$/.test(r) || !/^[A-Z]$/.test(m)) {
      setLine(t('links.m17mqtt.needBoth'))
      return
    }
    change({ action: 'link', reflector: r, module: m })
  }
  const waiting = waitLeft > 0
  const target = m17Target(link)

  return (
    <div className="m17-control" data-testid="link-control-m17-mqtt">
      <p className="detail">{t('links.m17mqtt.via')}</p>
      <p data-testid="m17-mqtt-linked">{notLinked(link) || !target ? t('links.m17mqtt.notLinked') : t('links.m17mqtt.linked', { target })}</p>
      <form className="m17-fields" noValidate onSubmit={search}>
        <div className="m17-field m17-reflector">
          <label htmlFor={`${id}-q`}>{t('links.m17mqtt.search')}</label>
          <input id={`${id}-q`} type="search" className="mono" translate="no" autoComplete="off" spellCheck={false} value={query} onChange={(e) => setQuery(e.target.value)} />
        </div>
        <div className="link-actions">
          <button type="submit" className="button" disabled={pending}>
            {t('links.m17mqtt.find')}
          </button>
          <button type="button" className="button" disabled={pending} onClick={() => void send(mqttStatus)}>
            {t('links.m17mqtt.status')}
          </button>
        </div>
      </form>
      {found && (
        <ul className="link-results m17-results" aria-label={t('links.m17mqtt.results')}>
          {found.map((r) => (
            <li key={r}>
              <button type="button" className="button link-result" aria-pressed={r === reflector} disabled={pending} onClick={() => setReflector(r)}>
                <span className="link-name" translate="no">
                  {r}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <form className="m17-fields" noValidate onSubmit={submit}>
        <div className="m17-field m17-reflector">
          <label htmlFor={`${id}-r`}>{t('links.m17mqtt.reflector')}</label>
          <input id={`${id}-r`} className="mono" translate="no" autoComplete="off" spellCheck={false} value={reflector} onChange={(e) => setReflector(e.target.value)} />
        </div>
        <div className="m17-field m17-module">
          <label htmlFor={`${id}-m`}>{t('links.m17.module')}</label>
          <input id={`${id}-m`} className="mono" maxLength={1} translate="no" autoComplete="off" spellCheck={false} value={module} onChange={(e) => setModule(e.target.value.toUpperCase())} />
        </div>
        <div className="link-actions">
          <button type="submit" className="button primary" disabled={pending || waiting} data-testid="m17-mqtt-link">
            {t('links.m17.link')}
          </button>
          <button type="button" className="button" disabled={pending || waiting} onClick={() => change({ action: 'unlink' })}>
            {t('links.m17.unlink')}
          </button>
        </div>
      </form>
      <p className="link-progress" role="status" data-testid="m17-mqtt-answer">
        {pending ? t('links.m17mqtt.pending') : line}
      </p>
      {waiting && <p className="detail">{t('links.m17mqtt.wait', { seconds: waitLeft })}</p>}
    </div>
  )
}
