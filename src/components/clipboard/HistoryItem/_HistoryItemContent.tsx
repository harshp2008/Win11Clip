/**
 * What a history row shows: the text, the image preview and the time.
 */
import { clsx } from 'clsx'
import type { ClipboardItem, ItemSource } from '../../../types/clipboard'
import { deviceColor } from '../../../utils/deviceColors'
import { useLayoutEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { thumbGeometry, FRAME_WIDTH } from './thumbGeometry'
import { listImageSrc } from './_HistoryItemUtils'

export function TextContent({
  item,
  isDark,
  effectiveCompact,
}: {
  item: ClipboardItem
  isDark: boolean
  effectiveCompact: boolean
}) {
  if (item.content.type !== 'Text' && item.content.type !== 'RichText') return null

  const textToDisplay = item.content.type === 'Text' ? item.content.data : item.content.data.plain

  return (
    <p
      className={clsx(
        // A long word without spaces breaks anywhere instead of pushing past the row; the
        // clamp ends the last line with an ellipsis.
        'text-sm whitespace-pre-wrap [overflow-wrap:anywhere]',
        effectiveCompact ? 'line-clamp-1' : 'line-clamp-3',
        isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
      )}
    >
      {textToDisplay}
    </p>
  )
}

/** An image row's picture: no icon, the whole content width, at most 96 px high (layout spec
 *  2026-12; thumbGeometry.ts). The size goes in the footer (Timestamp), never over it. */
export function ImageContent({
  item,
  isDark,
  effectiveCompact,
}: {
  item: ClipboardItem
  isDark: boolean
  effectiveCompact: boolean
}) {
  const frameRef = useRef<HTMLDivElement>(null)
  const image = item.content.type === 'Image' ? item.content.data : null
  // The frame's real width (it is the row's content width): the rule depends on it, and the
  // popup can be resized. FRAME_WIDTH until measured.
  const [frameWidth, setFrameWidth] = useState(FRAME_WIDTH)
  useLayoutEffect(() => {
    const frame = frameRef.current
    if (!frame) return
    const observer = new ResizeObserver(() => {
      const width = Math.round(frame.getBoundingClientRect().width)
      if (width > 0) setFrameWidth((old) => (old === width ? old : width))
    })
    observer.observe(frame)
    return () => observer.disconnect()
  }, [effectiveCompact])
  // For the GUI tests (only printed with W11C_SHOW_DEBUG=1): what the row really shows.
  useLayoutEffect(() => {
    const frame = frameRef.current
    const card = frame?.closest('[role="button"]')
    if (!frame || !card || !image) return
    const icon = card.querySelector('[data-testid="type-icon"]:not([hidden])')
    const footer = card.querySelector('[data-testid="item-footer"]')?.textContent ?? ''
    const f = frame.getBoundingClientRect()
    const c = card.getBoundingClientRect()
    invoke('debug_log', {
      message: `image row: ${image.width}x${image.height} frame=${Math.round(f.width)}x${Math.round(f.height)} card=${Math.round(c.height)} icon=${icon ? 'shown' : 'none'} footer=${footer}`,
    }).catch(() => {})
  }, [image, frameWidth])

  if (!image) return null
  const { width, height, has_alpha } = image
  const src = listImageSrc(item) ?? ''

  if (effectiveCompact) {
    return (
      <span
        className={clsx(
          'text-sm',
          isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
        )}
      >
        {width} × {height}
      </span>
    )
  }

  const g = thumbGeometry(width, height, has_alpha ?? false, frameWidth)
  const surface = isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
  return (
    <div
      className={clsx(
        'relative w-full overflow-hidden rounded',
        g.backdrop === 'surface' && surface
      )}
      ref={frameRef}
      style={{ height: g.frameHeight }}
      data-testid="image-frame"
    >
      {g.backdrop === 'blur' && g.mode === 'contain' && (
        <>
          <img
            src={src}
            alt=""
            aria-hidden
            draggable={false}
            className="absolute inset-0 h-full w-full scale-[1.15] object-cover blur-[14px]"
          />
          <div className={clsx('absolute inset-0', isDark ? 'bg-black/35' : 'bg-white/30')} />
        </>
      )}
      <img
        src={src}
        alt={`Image, ${width} × ${height}`}
        draggable={false}
        decoding="async"
        className={clsx(
          'absolute inset-0 m-auto',
          g.pixelated ? '[image-rendering:pixelated]' : 'h-full w-full',
          g.mode === 'cover' ? 'object-cover' : 'object-contain'
        )}
        style={g.pixelated ? { width: g.width, height: g.height } : undefined}
      />
    </div>
  )
}

/** Compact rows: a 32 × 24 cover thumbnail in place of the type icon. */
export function CompactImageThumb({ item }: { item: ClipboardItem }) {
  const src = listImageSrc(item)
  if (!src) return null
  return (
    <img
      src={src}
      alt=""
      aria-hidden
      draggable={false}
      className="h-6 w-8 flex-shrink-0 rounded object-cover"
    />
  )
}

export function Timestamp({
  show,
  isDark,
  timestamp,
  source,
  size,
}: {
  show: boolean
  isDark: boolean
  timestamp: string
  /** The device it came from (clipsync). */
  source?: ItemSource
  /** An image's pixel size, after the time: `12h ago · 555 × 669`. */
  size?: string
}) {
  if (!show) return null

  const formatTime = (timestamp: string) => {
    const date = new Date(timestamp)
    const now = new Date()
    const diffMs = now.getTime() - date.getTime()
    const diffMins = Math.floor(diffMs / 60000)
    const diffHours = Math.floor(diffMs / 3600000)

    if (diffMins < 1) return 'Just now'
    if (diffMins < 60) return `${diffMins}m ago`
    if (diffHours < 24) return `${diffHours}h ago`
    return date.toLocaleDateString()
  }

  return (
    <span
      className={clsx(
        'text-xs mt-1 block',
        isDark ? 'text-win11-text-tertiary' : 'text-win11Light-text-secondary'
      )}
      data-testid="item-footer"
    >
      {formatTime(timestamp)}
      {size && <span className="ml-1.5">· {size}</span>}
      {source && (
        <span className="ml-1.5" title={`Came from ${source.name} through clipsync`}>
          ·{' '}
          <span
            className="inline-block w-2 h-2 rounded-full align-middle mr-1"
            style={{ backgroundColor: deviceColor(source.color) }}
          />
          from {source.name}
        </span>
      )}
    </span>
  )
}
