/**
 * clipsync gives each device an identity colour by index: purple, teal, coral, pink, crimson,
 * brown (clipsync-lab docs/design/status-protocol.md). It names them but gives no shades;
 * these are Win11Clip's, chosen to read on both the dark and the light card.
 */
const DEVICE_COLORS = ['#9b6bd6', '#1fa39a', '#f0775a', '#e26aa6', '#c8324b', '#9a6a45']

/** The shade for a clipsync colour index; grey when there is none. */
export function deviceColor(index: number | null | undefined): string {
  if (index == null || index < 0 || index >= DEVICE_COLORS.length) return '#8a8a8a'
  return DEVICE_COLORS[index]
}

/** "48 KB", "3.1 MB": clipsync's (encrypted) size of a clip. */
export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}
