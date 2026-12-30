/**
 * Class names shared by the history row's parts (icon sizes, compact or not).
 */
import { clsx } from 'clsx'
import type { ClipboardItem } from '../../../types/clipboard'

export function getIconSize(effectiveCompact: boolean) {
  return effectiveCompact ? 'w-3 h-3' : 'w-4 h-4'
}

export function getIconContainerClasses(effectiveCompact: boolean) {
  return clsx(
    'flex-shrink-0 rounded-md flex items-center justify-center',
    effectiveCompact ? 'w-6 h-6' : 'w-8 h-8'
  )
}

/** The picture the list shows for an image item: its thumbnail, or the picture when small. */
export function listImageSrc(item: ClipboardItem): string | null {
  if (item.content.type !== 'Image') return null
  const { thumb, base64 } = item.content.data
  return `data:image/png;base64,${thumb ?? base64}`
}
