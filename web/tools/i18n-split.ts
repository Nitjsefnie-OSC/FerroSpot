// `npm run i18n:split`: move edits made in src/i18n/en.json into the area
// files (src/i18n/en/<area>.json), then run `npm run i18n`. For a branch
// that edited en.json before it was split (#815): merge main, run this, and
// commit. `--replace`: en.json becomes the whole catalogue. See
// runSplit() in tools/i18n-areas.ts.
import { join } from 'node:path'
import { nodeIo, runSplit } from './i18n-areas.ts'

const problems = runSplit(nodeIo(join(import.meta.dirname, '../src/i18n')), process.argv.slice(2))
if (problems.length > 0) {
  console.error(problems.join('\n'))
  process.exit(1)
}
console.log('Moved en.json into src/i18n/en/*.json and regenerated en.json and keys.gen.ts. Now `git add src/i18n`.')
