import { clsx } from 'clsx'
import { Image as ImageIcon, X, AlertTriangle } from 'lucide-react'
import type { ClipsyncPending } from '../../types/clipboard'
import { getCardBackgroundStyle, getTertiaryBackgroundStyle } from '../../utils/themeUtils'
import { deviceColor, formatBytes } from '../../utils/deviceColors'

/**
 * Holds the place of an image clipsync is still receiving from another device. The real item
 * replaces it when the image reaches the clipboard; after a timeout it says the image did not
 * arrive, and can be closed.
 */
export function ClipsyncPendingTile({
  pending,
  isDark,
  secondaryOpacity,
  onDismiss,
}: {
  pending: ClipsyncPending
  isDark: boolean
  secondaryOpacity: number
  onDismiss: (id: number) => void
}) {
  const failed = pending.state === 'failed'
  const secondary = isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
  const tertiary = isDark ? 'text-win11-text-tertiary' : 'text-win11Light-text-secondary'
  return (
    <div
      className={clsx(
        'relative rounded-win11 p-3 border border-dashed',
        isDark ? 'border-win11-border-subtle' : 'border-win11Light-border'
      )}
      style={getCardBackgroundStyle(isDark, secondaryOpacity)}
      role="status"
      aria-live="polite"
      data-testid="clipsync-pending"
    >
      <div className="flex items-start gap-3">
        <div
          className="w-8 h-8 rounded-md flex items-center justify-center shrink-0"
          style={getTertiaryBackgroundStyle(isDark, secondaryOpacity)}
        >
          {failed ? (
            <AlertTriangle className="w-4 h-4 text-win11-warning" />
          ) : (
            <ImageIcon className={clsx('w-4 h-4 animate-pulse', secondary)} />
          )}
        </div>
        <div className="flex-1 min-w-0">
          <div
            className={clsx(
              'text-sm',
              isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
            )}
          >
            {failed ? 'Image did not arrive' : 'Image arriving…'}
          </div>
          {!failed && (
            <div
              className={clsx(
                'mt-2 h-16 rounded-md animate-pulse',
                isDark ? 'bg-white/5' : 'bg-black/5'
              )}
            />
          )}
          <span
            className={clsx('text-xs mt-1 flex items-center gap-1.5 whitespace-nowrap', tertiary)}
          >
            <span
              className="inline-block w-2 h-2 rounded-full shrink-0"
              style={{ backgroundColor: deviceColor(pending.source.color) }}
            />
            <span className="truncate">from {pending.source.name}</span>
            {pending.bytes > 0 && (
              <span className="opacity-70">· {formatBytes(pending.bytes)}</span>
            )}
          </span>
          {failed && (
            <span className={clsx('text-xs mt-0.5 block opacity-70', tertiary)}>
              Copy it again on that device to resend it.
            </span>
          )}
        </div>
        <button
          onPointerDown={(e) => e.preventDefault()}
          onClick={() => onDismiss(pending.id)}
          className={clsx(
            'p-1.5 rounded-md transition-colors',
            tertiary,
            isDark ? 'hover:bg-win11-bg-tertiary' : 'hover:bg-win11Light-bg-tertiary'
          )}
          title="Close"
          tabIndex={-1}
        >
          <X className="w-4 h-4" />
        </button>
      </div>
    </div>
  )
}
