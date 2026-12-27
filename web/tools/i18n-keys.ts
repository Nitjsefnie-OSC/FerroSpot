// `npm run i18n`: check the catalogues, rewrite the English area files
// (src/i18n/en/<area>.json, tools/i18n-areas.ts) in their layout, and write
// src/i18n/en.json and src/i18n/keys.gen.ts from them. `--check` (`npm run
// lint`): fail instead of writing when a file is out of date. Node runs this
// TypeScript directly (type stripping).
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { nodeIo, runI18n } from './i18n-areas.ts'
import { checkCatalogueFiles } from './i18n.ts'

const dir = join(import.meta.dirname, '../src/i18n')
const { problems, enText } = runI18n(nodeIo(dir), process.argv.includes('--check'))
const translations = Object.fromEntries(
  readdirSync(dir)
    .filter((f) => f.endsWith('.json') && f !== 'en.json')
    .map((f) => [f, readFileSync(join(dir, f), 'utf8')]),
)
problems.push(...checkCatalogueFiles({ ...translations, 'en.json': enText }))
if (problems.length > 0) {
  console.error(problems.join('\n'))
  process.exit(1)
}
