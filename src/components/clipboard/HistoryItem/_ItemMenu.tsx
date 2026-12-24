/**
 * The history row's menu (Pin, Send to devices, Delete), opened from "…" or right-click.
 */
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { clsx } from 'clsx'
import { Pin, PinOff, Send, Trash2 } from 'lucide-react'
import { invoke } from '@tauri-apps/api/core'
import { placeMenu, type MenuAnchor } from './menuPlacement'

export interface ItemMenuAction {
  key: 'pin' | 'send' | 'delete'
  label: string
  /** A shortcut shown on the right, such as "Ctrl+click". */
  hint?: string
  danger?: boolean
  run: () => void
}

/**
 * The "..." menu of a clipboard item (Windows 11 style): Pin, Send to devices, Delete.
 * Rendered into document.body at a fixed point, so the list's scroll box does not clip it.
 * Arrow keys move, Enter or Space runs, Escape or a click elsewhere closes. Keys handled here
 * do not reach the window's own handlers (Escape would otherwise hide the popup).
 */
export function ItemMenu({
  anchor,
  actions,
  isDark,
  onClose,
}: {
  anchor: MenuAnchor
  actions: ItemMenuAction[]
  isDark: boolean
  onClose: (refocusItem: boolean) => void
}) {
  const menuRef = useRef<HTMLDivElement | null>(null)
  // Drawn hidden first, measured, then placed (before the browser paints it).
  const [pos, setPos] = useState<{ x: number; y: number } | null>(null)
  const [active, setActive] = useState(0)

  // Below the anchor, else above it, shifted to stay whole inside the window (menuPlacement.ts).
  // Placed again whenever its size changes: the "Send to devices" entry can appear while the
  // menu is open (clipsync's state arrives as an event), and a menu measured with two entries
  // then ran past the bottom edge with three.
  useLayoutEffect(() => {
    const el = menuRef.current
    if (!el) return
    const place = () => {
      const { width, height } = el.getBoundingClientRect()
      const view = { width: window.innerWidth, height: window.innerHeight }
      const at = placeMenu(anchor, { width, height }, view)
      setPos((old) => (old && old.x === at.x && old.y === at.y ? old : { x: at.x, y: at.y }))
      // For the GUI tests (only printed with W11C_SHOW_DEBUG=1).
      invoke('debug_log', {
        message: `item menu: x=${at.x} y=${at.y} w=${width} h=${height} side=${at.side} view=${view.width}x${view.height}`,
      }).catch(() => {})
    }
    place()
    const observer = new ResizeObserver(place)
    observer.observe(el)
    return () => observer.disconnect()
  }, [anchor])

  // Focus once placed: a hidden element cannot take focus, and the keys (Escape) must reach
  // the menu, not the window (where Escape hides the popup).
  useEffect(() => {
    if (!pos) return
    menuRef.current?.querySelectorAll<HTMLElement>('[role="menuitem"]')[active]?.focus()
  }, [active, pos])

  useEffect(() => {
    // A click elsewhere only closes the menu, as in Windows: it must not also paste the item
    // under the pointer. The click that follows this pointerdown is swallowed (dropped after
    // a moment if no click comes, e.g. after a drag).
    const away = (e: PointerEvent) => {
      if (menuRef.current?.contains(e.target as Node)) return
      const swallow = (click: MouseEvent) => {
        click.stopPropagation()
        click.preventDefault()
      }
      document.addEventListener('click', swallow, { capture: true, once: true })
      window.setTimeout(() => document.removeEventListener('click', swallow, true), 600)
      onClose(false)
    }
    const blur = () => onClose(false)
    // Capture: a click on another item closes the menu before that item reacts.
    document.addEventListener('pointerdown', away, true)
    window.addEventListener('blur', blur)
    window.addEventListener('resize', blur)
    document.addEventListener('scroll', blur, true)
    return () => {
      document.removeEventListener('pointerdown', away, true)
      window.removeEventListener('blur', blur)
      window.removeEventListener('resize', blur)
      document.removeEventListener('scroll', blur, true)
    }
  }, [onClose])

  const onKeyDown = (e: React.KeyboardEvent) => {
    e.stopPropagation()
    if (e.key === 'ArrowDown') {
      e.preventDefault()
      setActive((i) => (i + 1) % actions.length)
    } else if (e.key === 'ArrowUp') {
      e.preventDefault()
      setActive((i) => (i - 1 + actions.length) % actions.length)
    } else if (e.key === 'Home') {
      e.preventDefault()
      setActive(0)
    } else if (e.key === 'End') {
      e.preventDefault()
      setActive(actions.length - 1)
    } else if (e.key === 'Escape' || e.key === 'Tab') {
      e.preventDefault()
      onClose(true)
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      actions[active]?.run()
      onClose(true)
    }
  }

  const icon = (action: ItemMenuAction) => {
    const cls = 'w-4 h-4 shrink-0'
    if (action.key === 'pin') {
      return action.label === 'Unpin' ? <PinOff className={cls} /> : <Pin className={cls} />
    }
    if (action.key === 'send') return <Send className={cls} />
    return <Trash2 className={cls} />
  }

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      aria-label="Item actions"
      data-testid="item-menu"
      onKeyDown={onKeyDown}
      onClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.preventDefault()}
      className={clsx(
        'fixed z-50 min-w-[200px] py-1 rounded-win11 shadow-lg border text-sm select-none',
        isDark
          ? 'bg-[#2b2b2b] border-win11-border-subtle text-win11-text-primary'
          : 'bg-white border-win11Light-border text-win11Light-text-primary'
      )}
      style={pos ? { left: pos.x, top: pos.y } : { left: 0, top: 0, visibility: 'hidden' }}
    >
      {actions.map((action, i) => (
        <button
          key={action.key}
          role="menuitem"
          tabIndex={i === active ? 0 : -1}
          onPointerEnter={() => setActive(i)}
          onClick={() => {
            action.run()
            onClose(true)
          }}
          className={clsx(
            'w-full flex items-center gap-2.5 px-3 py-1.5 text-left outline-none',
            i === active && (isDark ? 'bg-white/10' : 'bg-black/5'),
            action.danger && 'hover:text-win11-error focus:text-win11-error'
          )}
        >
          {icon(action)}
          <span className="flex-1">{action.label}</span>
          {action.hint ? (
            <span
              className={clsx(
                'text-[11px] ml-3',
                isDark ? 'text-win11-text-tertiary' : 'text-win11Light-text-secondary'
              )}
            >
              {action.hint}
            </span>
          ) : null}
        </button>
      ))}
    </div>,
    document.body
  )
}
