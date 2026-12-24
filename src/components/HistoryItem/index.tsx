import { useCallback, forwardRef, useRef, useState } from 'react'
import { clsx } from 'clsx'
import { Pin, X, Image as ImageIcon, Type, Send, Check } from 'lucide-react'
import type { ClipboardItem } from '../../types/clipboard'
import { getCardBackgroundStyle, getTertiaryBackgroundStyle } from '../../utils/themeUtils'
import { useSmartActions } from '../../hooks/useSmartActions'
import { HistorySmartActions } from '../HistorySmartActions'
import { TextContent, ImageContent, Timestamp } from './_HistoryItemContent'
import { getIconSize, getIconContainerClasses } from './_HistoryItemUtils'

interface HistoryItemProps {
  item: ClipboardItem
  onPaste: (id: string, shiftHeld?: boolean) => void
  onDelete: (id: string) => void
  onTogglePin: (id: string) => void
  onFocus?: () => void
  index: number
  isFocused?: boolean
  isDark: boolean
  secondaryOpacity: number
  isCompact?: boolean
  // Feature flags passed from parent
  enableSmartActions: boolean
  enableUiPolish: boolean
  /** "Send to devices" through clipsync; absent while clipsync is not running. */
  onSendToDevices?: (id: string) => Promise<string>
}

type SendState = { kind: 'idle' } | { kind: 'busy' } | { kind: 'done' | 'error'; message: string }

export const HistoryItem = forwardRef<HTMLDivElement, HistoryItemProps>(function HistoryItem(
  {
    item,
    onPaste,
    onDelete,
    onTogglePin,
    onFocus,
    index,
    isFocused = false,
    isDark,
    secondaryOpacity,
    isCompact = false,
    enableSmartActions,
    enableUiPolish,
    onSendToDevices,
  },
  ref
) {
  const [send, setSend] = useState<SendState>({ kind: 'idle' })
  const internalRef = useRef<HTMLDivElement | null>(null)

  // Normalize forwarded ref and keep a local ref so we can safely call focus()
  const setRefs = useCallback(
    (el: HTMLDivElement | null) => {
      internalRef.current = el
      if (!ref) return
      if (typeof ref === 'function') {
        try {
          ref(el)
        } catch (err) {
          console.warn('Error in HistoryItem callback ref:', err)
        }
      } else {
        ;(ref as React.MutableRefObject<HTMLDivElement | null>).current = el
      }
    },
    [ref]
  )
  const isText = item.content.type === 'Text' || item.content.type === 'RichText'

  // Use compact mode only if enabled by flag
  const effectiveCompact = enableUiPolish ? isCompact : false
  const iconSize = getIconSize(effectiveCompact)
  const iconContainerClasses = getIconContainerClasses(effectiveCompact)

  // Smart Actions Hook
  const { colorPreview, linkAction, emailAction, handleSmartAction } = useSmartActions(
    item,
    enableSmartActions
  )

  // Handle paste on click
  const handleClick = useCallback(
    (e: React.MouseEvent | React.KeyboardEvent) => {
      onPaste(item.id, isText ? e.shiftKey : false)
    },
    [item.id, isText, onPaste]
  )

  // Send to devices; the result shows on the button for a moment
  const sendToDevices = useCallback(() => {
    if (!onSendToDevices || send.kind === 'busy') return
    setSend({ kind: 'busy' })
    onSendToDevices(item.id)
      .then((message) => setSend({ kind: 'done', message }))
      .catch((err) => setSend({ kind: 'error', message: String(err) }))
      .finally(() => {
        window.setTimeout(() => setSend({ kind: 'idle' }), 2500)
      })
  }, [item.id, onSendToDevices, send.kind])

  // Handle delete with stopPropagation
  const handleDelete = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation()
      onDelete(item.id)
    },
    [item.id, onDelete]
  )

  // Handle pin toggle with stopPropagation
  const handleTogglePin = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation()
      onTogglePin(item.id)
      // Keep focus on the item after toggling pin (clicking the button would steal focus)
      const raf = window.requestAnimationFrame(() => internalRef.current?.focus())
      // Best-effort: cancel the RAF if component unmounts synchronously.
      return () => window.cancelAnimationFrame(raf)
    },
    [item.id, onTogglePin]
  )

  // Prevent buttons from taking focus on pointer down (covers mouse/touch/pen)
  const handlePointerDownPreventDefault = useCallback((e: React.PointerEvent) => {
    e.preventDefault()
  }, [])

  // Prevent default context menu
  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault()
  }, [])

  // Apply an explicit visible ring for pinned+focused items so the ring shows
  // even if :focus-visible isn't triggered (e.g. after reopening the window).
  const pinnedAndFocused =
    item.pinned && isFocused
      ? `ring-2 ring-win11-bg-accent focus-visible:ring-2 focus-visible:ring-win11-bg-accent`
      : undefined

  return (
    <div
      ref={setRefs}
      className={clsx(
        // Base styles
        'group relative rounded-win11 cursor-pointer',
        effectiveCompact ? 'p-2' : 'p-3',
        'transition-all duration-150 ease-out',
        // Blue ring has priority
        pinnedAndFocused,
        // Otherwise default focused ring
        !pinnedAndFocused && isFocused ? `ring-1 ring-win11-bg-accent` : undefined,
        // Dark mode styles
        isDark
          ? 'hover:bg-win11-bg-card-hover border border-win11-border-subtle'
          : 'hover:bg-win11Light-bg-card-hover border border-win11Light-border',
        // Pinned indicator
        item.pinned && !pinnedAndFocused && `ring-1 ring-win11-bg-accent`,
        // Focus styles
        `focus:outline-none focus-visible:ring-2 focus-visible:ring-win11-bg-accent`
      )}
      onClick={handleClick}
      onContextMenu={handleContextMenu}
      onFocus={onFocus}
      role="button"
      tabIndex={isFocused ? 0 : -1}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && e.ctrlKey && onSendToDevices) {
          e.preventDefault()
          sendToDevices()
        } else if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          handleClick(e)
        }
      }}
      style={{
        animationDelay: `${index * 30}ms`,
        ...getCardBackgroundStyle(isDark, secondaryOpacity),
      }}
    >
      {/* Content type indicator */}
      <div className="flex items-start gap-3">
        {/* Icon */}
        <div
          className={clsx(iconContainerClasses, colorPreview && 'shadow-sm')}
          style={
            colorPreview && colorPreview.data
              ? { backgroundColor: colorPreview.data }
              : getTertiaryBackgroundStyle(isDark, secondaryOpacity)
          }
          title={colorPreview ? `Color: ${colorPreview.data}` : undefined}
        >
          {colorPreview ? null : isText ? (
            <Type
              className={clsx(
                iconSize,
                isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
              )}
            />
          ) : (
            <ImageIcon
              className={clsx(
                iconSize,
                isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
              )}
            />
          )}
        </div>

        {/* Content */}
        <div className="flex-1 min-w-0">
          <TextContent item={item} isDark={isDark} effectiveCompact={effectiveCompact} />
          <ImageContent item={item} isDark={isDark} effectiveCompact={effectiveCompact} />
          <Timestamp
            show={!effectiveCompact}
            isDark={isDark}
            timestamp={item.timestamp}
            source={item.source}
          />
          {send.kind === 'done' || send.kind === 'error' ? (
            <span
              className={clsx(
                'text-xs mt-1 block',
                send.kind === 'error'
                  ? 'text-win11-error'
                  : isDark
                    ? 'text-win11-text-secondary'
                    : 'text-win11Light-text-secondary'
              )}
              role="status"
            >
              {send.kind === 'done' ? `clipsync: ${send.message}` : send.message}
            </span>
          ) : null}
        </div>

        {/* Action buttons - visible on hover */}
        <div
          className={clsx(
            'flex items-center gap-1 opacity-0 group-hover:opacity-100',
            'transition-opacity duration-150'
          )}
        >
          {/* Smart Actions Buttons */}
          <HistorySmartActions
            linkAction={linkAction}
            emailAction={emailAction}
            isDark={isDark}
            onActionClick={handleSmartAction}
          />

          {/* Send to devices (clipsync) */}
          {onSendToDevices && (
            <button
              onPointerDown={handlePointerDownPreventDefault}
              onClick={(e) => {
                e.stopPropagation()
                sendToDevices()
              }}
              className={clsx(
                'p-1.5 rounded-md transition-colors',
                isDark
                  ? 'text-win11-text-tertiary hover:bg-win11-bg-tertiary'
                  : 'text-win11Light-text-secondary hover:bg-win11Light-bg-tertiary',
                send.kind === 'busy' && 'animate-pulse'
              )}
              title="Send to devices (Ctrl+Enter)"
              aria-label="Send to devices"
              tabIndex={-1}
            >
              {send.kind === 'done' ? <Check className="w-4 h-4" /> : <Send className="w-4 h-4" />}
            </button>
          )}

          {/* Pin button */}
          <button
            onPointerDown={handlePointerDownPreventDefault}
            onClick={handleTogglePin}
            className={clsx(
              'p-1.5 rounded-md transition-colors',
              isDark ? 'hover:bg-win11-bg-tertiary' : 'hover:bg-win11Light-bg-tertiary',
              item.pinned
                ? 'text-win11-bg-accent'
                : isDark
                  ? 'text-win11-text-tertiary'
                  : 'text-win11Light-text-secondary'
            )}
            title={item.pinned ? 'Unpin' : 'Pin'}
            tabIndex={-1}
          >
            <Pin className="w-4 h-4" fill={item.pinned ? 'currentColor' : 'none'} />
          </button>

          {/* Delete button */}
          <button
            onPointerDown={handlePointerDownPreventDefault}
            onClick={handleDelete}
            className={clsx(
              'p-1.5 rounded-md transition-colors',
              isDark
                ? 'text-win11-text-tertiary hover:bg-win11-bg-tertiary'
                : 'text-win11Light-text-secondary hover:bg-win11Light-bg-tertiary',
              'hover:text-win11-error'
            )}
            title="Delete"
            tabIndex={-1}
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Pinned badge */}
      {item.pinned && (
        <div className="absolute -top-1 -right-1 w-2 h-2 rounded-full bg-win11-bg-accent" />
      )}

    </div>
  )
})
