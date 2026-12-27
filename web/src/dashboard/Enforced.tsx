// The dashboard toolbar while the hotspot enforces its default layout
// (#426 part B6c, `[dashboard] disable_user_layouts`, docs/ux.md "Enforced
// layout"): for anyone but an admin, a quiet note in *Edit layout*'s place,
// and *Export*, which downloads the station default.
import { getJson } from '../api.ts'
import { t } from '../i18n/index.ts'
import Icon from '../icons.tsx'
import { useHealth } from '../queries.ts'
import { DEFAULT_FILE, download, exportText, fileName } from './layoutFile.ts'
import { currentLayout, decodeDoc, DEFAULT_LAYOUT_URL, EMPTY, type LayoutDoc } from './layoutSync.ts'

export function EnforcedNote() {
  const health = useHealth()
  const version = health.state === 'ok' ? health.data.version : ''
  const onExport = async () => {
    let doc: LayoutDoc
    try {
      doc = (await getJson(DEFAULT_LAYOUT_URL, decodeDoc)) ?? EMPTY
    } catch {
      // Offline: the layout on screen is the default (its folds aside).
      doc = currentLayout()
    }
    const now = new Date()
    download(fileName(now, DEFAULT_FILE), exportText(doc, version, now))
  }
  return (
    <>
      {/* Plain text, not a live region (B6-39). */}
      <p className="dash-enforced">
        <Icon name="lock" />
        {t('dashboard.enforced.note')}
      </p>
      <button type="button" className="button ghost" aria-label={t('dashboard.enforced.exportName')} onClick={() => void onExport()}>
        {t('dashboard.enforced.export')}
      </button>
    </>
  )
}
