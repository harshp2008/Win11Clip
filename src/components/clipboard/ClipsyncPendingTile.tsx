import { clsx } from 'clsx'
import { Image as ImageIcon, X, AlertTriangle } from 'lucide-react'
import type { ClipsyncPending } from '../../types/clipboard'
import { getCardBackgroundStyle } from '../../utils/themeUtils'
import { deviceColor, formatBytes } from '../../utils/deviceColors'
import { FRAME_MAX_HEIGHT } from './HistoryItem/thumbGeometry'
import { tilePhase, tileFailure } from '../../utils/tileText'

/**
 * Holds the place of an image clipsync is still receiving from another device, where the image
 * will land in the list (src/utils/tileOrder.ts). It is built like an image row (same padding,
 * a 96 px frame, the footer line), so when the image takes its place nothing around it moves
 * (only a wide or tiny picture, whose frame is lower, shrinks the row). Arriving, it shows the
 * sender and clipsync's phase (the feed has no byte progress); failed, why, with a × to close
 * it. Clicking or pasting it does nothing: there is nothing to paste yet, and a click must not
 * paste some other item (it is not a button and takes no focus).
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
  const primary = isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
  const secondary = isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
  const tertiary = isDark ? 'text-win11-text-tertiary' : 'text-win11Light-text-secondary'
  const from = pending.source.name
  const title = failed ? 'Image did not arrive' : tilePhase(pending.phase, from)
  const detail = failed ? tileFailure(pending.reason, from) : null
  return (
    <div
      className={clsx(
        'group relative rounded-win11 px-[12px] py-[8px] cursor-default select-none',
        'border border-dashed',
        failed
          ? 'border-win11-warning/60'
          : isDark
            ? 'border-win11-border-subtle'
            : 'border-win11Light-border'
      )}
      style={getCardBackgroundStyle(isDark, secondaryOpacity)}
      role="status"
      aria-live="polite"
      aria-label={failed ? `${title}. ${detail}` : `${title}. It can be pasted once it is here.`}
      title={failed ? undefined : 'Still arriving: it can be pasted once it is here'}
      data-testid="clipsync-pending"
      data-tile-id={pending.id}
      data-tile-state={pending.state}
      data-tile-phase={pending.phase ?? ''}
    >
      <div className="flex items-start gap-3">
        <div className="flex-1 min-w-0">
          <div
            className={clsx(
              'relative w-full overflow-hidden rounded flex flex-col items-center justify-center gap-1 text-center px-3',
              !failed && 'animate-pulse motion-reduce:animate-none',
              isDark ? 'bg-white/5' : 'bg-black/5'
            )}
            style={{ height: FRAME_MAX_HEIGHT }}
            data-testid="tile-frame"
          >
            {failed ? (
              <AlertTriangle className="w-4 h-4 text-win11-warning" aria-hidden />
            ) : (
              <ImageIcon className={clsx('w-4 h-4', secondary)} aria-hidden />
            )}
            <span className={clsx('text-sm leading-tight', primary)}>{title}</span>
            {detail && (
              <span className={clsx('text-xs leading-tight line-clamp-2', tertiary)}>{detail}</span>
            )}
          </div>
          <span
            className={clsx('text-xs mt-1 block whitespace-nowrap truncate', tertiary)}
            data-testid="tile-footer"
          >
            {failed ? 'Not here' : 'Arriving'}
            {pending.bytes > 0 && <span className="ml-1.5">· {formatBytes(pending.bytes)}</span>}
            <span className="ml-1.5">
              ·{' '}
              <span
                className="inline-block w-2 h-2 rounded-full align-middle mr-1"
                style={{ backgroundColor: deviceColor(pending.source.color) }}
              />
              {from}
            </span>
          </span>
        </div>
        {/* The controls' column, as on a history row; only a failed tile can be closed (an
            arriving one ends by itself: it arrives, or clipsync says it failed). */}
        <div className="-my-1.5 -mr-1.5 flex shrink-0 items-start w-7">
          {failed && (
            <button
              onPointerDown={(e) => e.preventDefault()}
              onClick={() => onDismiss(pending.id)}
              className={clsx(
                'p-1.5 rounded-md transition-colors',
                tertiary,
                isDark ? 'hover:bg-win11-bg-tertiary' : 'hover:bg-win11Light-bg-tertiary'
              )}
              title="Close"
              aria-label="Close"
              tabIndex={-1}
              data-testid="tile-close"
            >
              <X className="w-4 h-4" />
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
