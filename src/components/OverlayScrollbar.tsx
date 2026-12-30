import { useCallback, useEffect, useRef, useState, type RefObject } from 'react'
import { clsx } from 'clsx'
import {
  EDGE,
  END,
  HIT_WIDTH,
  THICK,
  THIN,
  scrollTopForDrag,
  thumbGeometry,
  type ThumbGeometry,
} from './overlayScrollbarGeometry'

/**
 * A thin overlay scrollbar that grows on hover, drawn by the page (GNOME and macOS style).
 *
 * WebKitGTK's own overlay scrollbar widens over the content on hover, and a styled
 * `::-webkit-scrollbar` cannot change width on hover, so the native one is hidden
 * (`scrollbar-overlay` on the scroll box) and this one is drawn in the box's right inset
 * instead. It takes no layout space; at its widest it stays inside `HIT_WIDTH` (16 px), which
 * callers keep free of content (the clipboard rows and the picker cells end 16 px from the
 * edge), so it never covers a row. Its colour comes from `isDark` on every render, so it follows a theme change.
 *
 * Render it as the last child of `host`, a `position: relative` element whose first child is
 * the scroll box.
 */
export function OverlayScrollbar({
  host,
  isDark,
}: {
  host: RefObject<HTMLElement | null>
  isDark: boolean
}) {
  const [box, setBox] = useState<HTMLElement | null>(null)
  const boxRef = useRef<HTMLElement | null>(null)
  const [geometry, setGeometry] = useState<ThumbGeometry | null>(null)
  const [hovered, setHovered] = useState(false)
  const [dragging, setDragging] = useState(false)

  // The scroll box: the host's first child (found again if it is replaced).
  useEffect(() => {
    const element = host.current
    if (!element) return
    const find = () => {
      const first = element.firstElementChild
      const next = first instanceof HTMLElement ? first : null
      boxRef.current = next
      setBox(next)
    }
    find()
    const observer = new MutationObserver(find)
    observer.observe(element, { childList: true })
    return () => observer.disconnect()
  }, [host])

  const update = useCallback(() => {
    const element = boxRef.current
    if (!element) return
    const next = thumbGeometry(
      element.scrollTop,
      element.scrollHeight,
      element.clientHeight,
      element.clientHeight - 2 * END
    )
    setGeometry((old) =>
      old && next && Math.abs(old.top - next.top) < 0.5 && Math.abs(old.height - next.height) < 0.5
        ? old
        : next
    )
  }, [])

  // Follow scrolling and every change of size: the box's own and its content's.
  useEffect(() => {
    if (!box) return
    const first = requestAnimationFrame(update)
    box.addEventListener('scroll', update, { passive: true })
    const sizes = new ResizeObserver(update)
    const observeChildren = () => {
      sizes.disconnect()
      sizes.observe(box)
      for (const child of Array.from(box.children)) sizes.observe(child)
    }
    observeChildren()
    const children = new MutationObserver(() => {
      observeChildren()
      update()
    })
    children.observe(box, { childList: true })
    return () => {
      cancelAnimationFrame(first)
      box.removeEventListener('scroll', update)
      sizes.disconnect()
      children.disconnect()
    }
  }, [box, update])

  // A press on the strip beside the thumb (the whole strip is the target, not only the thin
  // thumb) starts a drag; above or below it pages towards the pointer. The drag follows the
  // window's pointer events, so it goes on when the pointer leaves the strip.
  const onDown = (e: React.PointerEvent<HTMLDivElement>) => {
    const element = boxRef.current
    if (!element || !geometry || e.button !== 0) return
    e.preventDefault()
    e.stopPropagation()
    const y = e.clientY - e.currentTarget.getBoundingClientRect().top - END
    if (y < geometry.top || y > geometry.top + geometry.height) {
      const page = element.clientHeight * 0.9
      element.scrollBy({ top: y < geometry.top ? -page : page })
      return
    }
    const start = { y: e.clientY, scrollTop: element.scrollTop, thumb: geometry.height }
    const move = (event: PointerEvent) => {
      if (event.buttons === 0) {
        // The release went elsewhere (a grab): end the drag.
        up()
        return
      }
      element.scrollTop = scrollTopForDrag(
        start.scrollTop,
        event.clientY - start.y,
        element.scrollHeight,
        element.clientHeight,
        element.clientHeight - 2 * END,
        start.thumb
      )
    }
    const up = () => {
      globalThis.removeEventListener('pointermove', move)
      globalThis.removeEventListener('pointerup', up)
      globalThis.removeEventListener('pointercancel', up)
      setDragging(false)
    }
    globalThis.addEventListener('pointermove', move)
    globalThis.addEventListener('pointerup', up)
    globalThis.addEventListener('pointercancel', up)
    setDragging(true)
  }

  if (!geometry) return null
  const thick = hovered || dragging
  return (
    <div
      data-overlay-scrollbar
      aria-hidden
      className="absolute top-0 right-0 bottom-0 z-20"
      style={{ width: HIT_WIDTH }}
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      onPointerDown={onDown}
    >
      <div
        data-overlay-scrollbar-thumb
        className={clsx(
          'pointer-events-none absolute rounded-full transition-[width,background-color] duration-150 ease-out',
          isDark ? (thick ? 'bg-white/60' : 'bg-white/40') : thick ? 'bg-black/50' : 'bg-black/35'
        )}
        style={{
          right: EDGE,
          top: END + geometry.top,
          height: geometry.height,
          width: thick ? THICK : THIN,
        }}
      />
    </div>
  )
}
