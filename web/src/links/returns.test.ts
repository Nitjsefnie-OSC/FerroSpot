// The returns line's wording rules (#610 UI criteria 9 to 13 and 15), and
// when there is no line.
import { describe, expect, it } from 'vitest'
import { t, type MessageKey } from '../i18n/index.ts'
import type { Returns } from './api.ts'
import { isDefault, restartNames, returnsLine } from './returns.ts'

const say = t as (key: MessageKey, params: object) => string
const text = (returns: Returns | undefined, linked?: string) => {
  const line = returnsLine(returns, linked)
  return line && say(line.key, { target: line.target, minutes: line.minutes })
}
const KC = 'US-KCWide'
const quiet = (to: 'startup' | 'unlink') => ({ minutes: 15, to })

describe('returnsLine', () => {
  it.each<[string, Returns, string | undefined, string | undefined]>([
    ['restart only', { startup: KC, fixed: false }, 'US-America Link', 'Returns to US-KCWide on restart.'],
    ['restart or a quiet spell', { startup: KC, quiet: quiet('startup'), fixed: false }, 'US-America Link', 'Returns to US-KCWide on restart or after 15 min without traffic.'],
    ['restart, and a quiet spell unlinks', { startup: KC, quiet: quiet('unlink'), fixed: false }, 'US-America Link', 'Returns to US-KCWide on restart. Unlinks after 15 min without traffic.'],
    ['no default link', { fixed: false }, KC, 'Unlinks on restart.'],
    ['no default link, with a quiet spell', { quiet: quiet('unlink'), fixed: false }, KC, 'Unlinks on restart or after 15 min without traffic.'],
    ['fixed', { startup: 'XRF757 C', fixed: true }, 'DCS001 A', 'Always returns to XRF757 C.'],
    ['a default link the list lost', { startup: KC, found: false, fixed: false }, 'US-America Link', "Starts unlinked: the default link US-KCWide isn't in the reflector list."],
    ['not linked, and it starts linked', { startup: KC, quiet: quiet('unlink'), fixed: false }, undefined, 'Returns to US-KCWide on restart.'],
    ['not linked, with a quiet spell that returns', { startup: KC, quiet: quiet('startup'), fixed: false }, undefined, 'Returns to US-KCWide on restart.'],
    // Nothing lands anywhere else: no line.
    ['linked to the default', { startup: KC, quiet: quiet('startup'), fixed: false }, 'us-kcwide ', undefined],
    ['fixed, on the default', { startup: 'XRF757 C', fixed: true }, 'XRF757 C', undefined],
    ['not linked, no default', { quiet: quiet('unlink'), fixed: false }, undefined, undefined],
    ['not linked, a default the list lost', { startup: KC, found: false, fixed: false }, undefined, undefined],
  ])('%s', (_name, returns, linked, want) => {
    expect(text(returns, linked)).toBe(want)
  })

  it('has no line for a mode without the facts', () => {
    expect(returnsLine(undefined, KC)).toBeUndefined()
  })

  it('offers Keep only for a link, and never in fixed mode', () => {
    expect(returnsLine({ startup: KC, fixed: false }, 'US-America Link')).toMatchObject({ keep: true })
    expect(returnsLine({ fixed: false }, KC)).toMatchObject({ keep: true })
    expect(returnsLine({ startup: KC, found: false, fixed: false }, 'US-America Link')).toMatchObject({ keep: true, missing: true })
    expect(returnsLine({ startup: KC, fixed: false }, undefined)).toMatchObject({ keep: false })
    expect(returnsLine({ startup: 'XRF757 C', fixed: true }, 'DCS001 A')).toMatchObject({ keep: false })
  })
})

describe('isDefault', () => {
  it('is the link the hotspot starts on, when the list has it', () => {
    expect(isDefault({ startup: KC, fixed: false }, 'US-KCWIDE')).toBe(true)
    expect(isDefault({ startup: KC, found: false, fixed: false }, KC)).toBe(false)
    expect(isDefault({ startup: KC, fixed: false }, 'US-America Link')).toBe(false)
    expect(isDefault({ fixed: false }, undefined)).toBe(false)
    expect(isDefault(undefined, KC)).toBe(false)
  })
})

describe('restartNames', () => {
  it('names the programs, and says an unknown one as it is', () => {
    expect(restartNames(['ysfgateway'])).toBe('YSFGateway')
    expect(restartNames(['mmdvm-host', 'dstargateway', 'other'])).toBe('MMDVM-Host, DStarGateway and other')
  })
})
