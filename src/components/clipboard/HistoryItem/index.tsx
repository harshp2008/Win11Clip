/**
 * One history row: click pastes, Shift+click pastes into a terminal, right-click or "…" opens
 * the item menu. While clipsync runs, a click with Ctrl held sends the item to the other
 * devices (Send flow B): the row under the pointer, or the selected one, shows the send cue
 * (`sendCue`), and its "…" button shows the send's progress, so the row never changes height.
 */
import { useCallback, useEffect, forwardRef, useRef, useState } from 'react'
import { clsx } from 'clsx'
import {
  AlertCircle,
  Check,
  Clock,
  Image as ImageIcon,
  Loader2,
  MoreHorizontal,
  Send,
  Type,
} from 'lucide-react'
import type { ClipboardItem, SendOutcome } from '../../../types/clipboard'
import { isSendGesture } from '../../../utils/sendMode'
import { getCardBackgroundStyle, getTertiaryBackgroundStyle } from '../../../utils/themeUtils'
import { useSmartActions } from '../../../hooks/useSmartActions'
import { HistorySmartActions } from '../HistorySmartActions'
import { TextContent, ImageContent, Timestamp, CompactImageThumb } from './_HistoryItemContent'
import { getIconSize, getIconContainerClasses } from './_HistoryItemUtils'
import { ItemMenu, type ItemMenuAction } from './_ItemMenu'
import { anchorForButton, anchorForPointer, type MenuAnchor } from './menuPlacement'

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
  onSendToDevices?: (id: string) => Promise<SendOutcome>
  /** Ctrl is held and this is the row a click (or Ctrl+Enter) would send. */
  sendCue?: boolean
  /** The pointer came onto the row (true) or left it (false). */
  onHoverChange?: (hovered: boolean) => void
}

/** The send's progress, shown by the "…" button's icon (no text in the row). */
type SendState = { kind: 'idle' } | { kind: 'busy' } | { kind: 'done'; outcome: SendOutcome }

/** How long the result icon stays on the button. */
const SEND_ICON_MS = 1500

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
    sendCue = false,
    onHoverChange,
  },
  ref
) {
  const [send, setSend] = useState<SendState>({ kind: 'idle' })
  // Where the "..." menu is open (window coordinates), or null.
  const [menuAt, setMenuAt] = useState<MenuAnchor | null>(null)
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
  const isImage = item.content.type === 'Image'
  let imageSize: string | undefined
  if (item.content.type === 'Image') {
    const { width, height, shrunk_from } = item.content.data
    imageSize = `${width} × ${height}`
    // Too large to keep as it was (Win11Clip B59): a paste gives the smaller copy.
    if (shrunk_from) imageSize += ` (copied as ${shrunk_from[0]} × ${shrunk_from[1]})`
  }

  // Use compact mode only if enabled by flag
  const effectiveCompact = enableUiPolish ? isCompact : false
  const iconSize = getIconSize(effectiveCompact)
  const iconContainerClasses = getIconContainerClasses(effectiveCompact)

  // Smart Actions Hook
  const { colorPreview, linkAction, emailAction, handleSmartAction } = useSmartActions(
    item,
    enableSmartActions
  )

  // Send to devices. The words go to the panel's bottom notice (ClipboardApp); here only the
  // icon: a spinner, then a check, a clock (goes out later) or a "!" for SEND_ICON_MS.
  const sendTimer = useRef<number | null>(null)
  useEffect(
    () => () => {
      if (sendTimer.current !== null) window.clearTimeout(sendTimer.current)
    },
    []
  )
  const sendToDevices = useCallback(() => {
    if (!onSendToDevices || send.kind === 'busy') return
    if (sendTimer.current !== null) window.clearTimeout(sendTimer.current)
    setSend({ kind: 'busy' })
    onSendToDevices(item.id)
      .catch((err): SendOutcome => ({
        state: 'failed',
        text: `Not sent: ${String(err).slice(0, 80)}`,
      }))
      .then((outcome) => {
        setSend({ kind: 'done', outcome })
        sendTimer.current = window.setTimeout(() => {
          sendTimer.current = null
          setSend({ kind: 'idle' })
        }, SEND_ICON_MS)
      })
  }, [item.id, onSendToDevices, send.kind])

  // Click pastes; Shift+click pastes into a terminal; with Ctrl held it sends to devices while
  // clipsync runs (without clipsync, Ctrl+click pastes as before).
  const handleClick = useCallback(
    (e: React.MouseEvent | React.KeyboardEvent) => {
      if (onSendToDevices && isSendGesture(e)) {
        sendToDevices()
        return
      }
      onPaste(item.id, isText ? e.shiftKey : false)
    },
    [item.id, isText, onPaste, onSendToDevices, sendToDevices]
  )

  // The "..." menu: Pin, Send to devices (while clipsync runs), Delete.
  const menuActions: ItemMenuAction[] = [
    {
      key: 'pin',
      label: item.pinned ? 'Unpin' : 'Pin',
      run: () => onTogglePin(item.id),
    },
    ...(onSendToDevices
      ? [{ key: 'send' as const, label: 'Send to devices', hint: 'Ctrl+click', run: sendToDevices }]
      : []),
    { key: 'delete', label: 'Delete', danger: true, run: () => onDelete(item.id) },
  ]

  // Below the "…" button, or above the whole row when there is no room below.
  const openMenuAtButton = useCallback((button: HTMLElement) => {
    const row = internalRef.current?.getBoundingClientRect() ?? button.getBoundingClientRect()
    setMenuAt(anchorForButton(button.getBoundingClientRect(), row, 200))
  }, [])

  const closeMenu = useCallback((refocusItem: boolean) => {
    setMenuAt(null)
    if (refocusItem) {
      window.requestAnimationFrame(() => internalRef.current?.focus())
    }
  }, [])

  // Prevent buttons from taking focus on pointer down (covers mouse/touch/pen)
  const handlePointerDownPreventDefault = useCallback((e: React.PointerEvent) => {
    e.preventDefault()
  }, [])

  // Right-click opens the same menu at the pointer
  const handleContextMenu = useCallback((e: React.MouseEvent) => {
    e.preventDefault()
    setMenuAt(anchorForPointer(e.clientX, e.clientY))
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
        // Image rows: 8 px top and bottom, so the picture sits close to the edge (layout spec)
        effectiveCompact ? 'p-2' : isImage ? 'px-[12px] py-[8px]' : 'p-3',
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
      onPointerEnter={onHoverChange ? () => onHoverChange(true) : undefined}
      onPointerLeave={onHoverChange ? () => onHoverChange(false) : undefined}
      data-send-cue={sendCue || undefined}
      data-item-id={item.id}
      role="button"
      tabIndex={isFocused ? 0 : -1}
      onKeyDown={(e) => {
        if (e.key === 'Enter' && onSendToDevices && isSendGesture(e)) {
          // Ctrl+Enter sends the selected item
          e.preventDefault()
          sendToDevices()
        } else if (e.key === 'ContextMenu' || (e.key === 'F10' && e.shiftKey)) {
          e.preventDefault()
          openMenuAtButton(e.currentTarget as HTMLElement)
        } else if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          handleClick(e)
        }
      }}
      style={{
        animationDelay: `${index * 30}ms`,
        ...getCardBackgroundStyle(isDark, secondaryOpacity),
        // The send cue: an outline drawn inside the border and a light accent tint over the
        // card, so nothing moves or grows, and it cannot pass for the selection ring. Inline,
        // because `focus:outline-none` would hide a class on the selected (focused) row.
        ...(sendCue
          ? {
              outline: `2px solid ${SEND_ACCENT}`,
              outlineOffset: '-2px',
              backgroundImage: `linear-gradient(${SEND_TINT[isDark ? 'dark' : 'light']}, ${SEND_TINT[isDark ? 'dark' : 'light']})`,
            }
          : null),
      }}
    >
      {/* Content type indicator */}
      <div className="flex items-start gap-3">
        {/* Icon: none on image rows (the picture is the row); compact rows show a small
            thumbnail in its place. */}
        {isImage && effectiveCompact ? <CompactImageThumb item={item} /> : null}
        <div
          hidden={isImage}
          data-testid="type-icon"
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
            size={imageSize}
          />
        </div>

        {/* The controls' own column, kept on every row whether it is hovered or not, so the
            text always ends before it (Harsh, 24 Dec: text ran under the "..." button and the
            scrollbar). The buttons only show on hover or while the menu is open. */}
        <div
          className={clsx(
            '-my-1.5 -mr-1.5 flex shrink-0 items-start gap-0.5',
            'opacity-0 group-hover:opacity-100',
            (menuAt || sendCue || send.kind !== 'idle') && 'opacity-100',
            'transition-opacity duration-150'
          )}
          data-testid="item-controls"
        >
          {/* Smart Actions Buttons */}
          <HistorySmartActions
            linkAction={linkAction}
            emailAction={emailAction}
            isDark={isDark}
            onActionClick={handleSmartAction}
          />

          <button
            onPointerDown={handlePointerDownPreventDefault}
            onClick={(e) => {
              e.stopPropagation()
              // With Ctrl held the button is the send cue: a click on it sends, like the row.
              if (onSendToDevices && isSendGesture(e)) sendToDevices()
              else if (menuAt) closeMenu(false)
              else openMenuAtButton(e.currentTarget)
            }}
            className={clsx(
              'p-1.5 rounded-md transition-colors',
              isDark
                ? 'text-win11-text-secondary hover:bg-win11-bg-tertiary'
                : 'text-win11Light-text-secondary hover:bg-win11Light-bg-tertiary'
            )}
            title={sendCue ? 'Send to devices' : 'More'}
            aria-label={sendCue ? 'Send to devices' : 'More actions'}
            aria-haspopup="menu"
            aria-expanded={menuAt !== null}
            data-testid="item-more"
            data-send={send.kind === 'done' ? send.outcome.state : send.kind}
            tabIndex={-1}
          >
            <SendIcon send={send} cue={sendCue} isDark={isDark} />
          </button>
        </div>
      </div>

      {menuAt && (
        <ItemMenu anchor={menuAt} actions={menuActions} isDark={isDark} onClose={closeMenu} />
      )}

      {/* Pinned badge */}
      {item.pinned && (
        <div className="absolute -top-1 -right-1 w-2 h-2 rounded-full bg-win11-bg-accent" />
      )}
    </div>
  )
})

/** The send cue's colour: the app's accent (`win11-bg-accent`). */
const SEND_ACCENT = '#0078d4'
/** The accent over the card while the cue shows. */
const SEND_TINT = { dark: 'rgba(0, 120, 212, 0.22)', light: 'rgba(0, 120, 212, 0.10)' }

/** The "…" button's icon: the send's progress or result, the send cue, or "…". */
function SendIcon({ send, cue, isDark }: { send: SendState; cue: boolean; isDark: boolean }) {
  const cls = 'w-4 h-4'
  if (send.kind === 'busy') return <Loader2 className={clsx(cls, 'animate-spin')} />
  if (send.kind === 'done') {
    const { state } = send.outcome
    if (state === 'sent')
      return <Check className={clsx(cls, isDark ? 'text-green-400' : 'text-green-700')} />
    if (state === 'later') return <Clock className={cls} />
    return <AlertCircle className={clsx(cls, 'text-win11-error')} />
  }
  if (cue) return <Send className={cls} style={{ color: SEND_ACCENT }} />
  return <MoreHorizontal className={cls} />
}
