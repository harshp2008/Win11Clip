/**
 * Where an incoming-image tile sits in the unpinned history (newest first): directly above the
 * first item older than it. The backend inserts the arriving image at the same index
 * (src-tauri/src/tile_order.rs), so the image takes the tile's place and nothing around it
 * moves. Both follow src-tauri/tests/data/tile_order_cases.json.
 */
import type { ClipboardItem, TileKey } from '../types/clipboard'

/** Whether `a` is older than `b`: by the sender's order when both have one, else by when
 *  their tiles opened. */
export function keyOlder(a: TileKey, b: TileKey): boolean {
  if (a.order && b.order) {
    const [x, y] = [a.order, b.order]
    if (x[0] !== y[0]) return x[0] < y[0]
    if (x[1] !== y[1]) return x[1] < y[1]
    return x[2] < y[2]
  }
  return a.opened_ms < b.opened_ms
}

/** Whether two keys name the same tile. */
export function sameKey(a: TileKey | undefined, b: TileKey): boolean {
  if (!a || a.opened_ms !== b.opened_ms) return false
  if (!a.order || !b.order) return !a.order && !b.order
  return a.order.every((v, i) => v === b.order?.[i])
}

/** The tiles whose image is not in the list yet (a landing tile is shown until it is). */
export function tilesNotLanded<T extends { key: TileKey }>(
  items: Pick<ClipboardItem, 'slot'>[],
  tiles: T[]
): T[] {
  return tiles.filter((tile) => !items.some((item) => sameKey(item.slot, tile.key)))
}

/** Whether a history item (its time in ms and the tile it replaced, if any) is older than a
 *  tile. */
export function itemOlder(timestampMs: number, slot: TileKey | undefined, tile: TileKey): boolean {
  return slot ? keyOlder(slot, tile) : timestampMs <= tile.opened_ms
}

/** The index in the unpinned list that the tile sits at (the list's length: at the end). */
export function tilePosition(
  items: { timestampMs: number; slot?: TileKey }[],
  tile: TileKey
): number {
  const i = items.findIndex((item) => itemOlder(item.timestampMs, item.slot, tile))
  return i < 0 ? items.length : i
}

/**
 * The tiles grouped by the index of the unpinned item they sit above (`items.length`: after
 * the last), newest first within a group, as the list is.
 */
export function placeTiles<T extends { key: TileKey }>(
  items: Pick<ClipboardItem, 'timestamp' | 'slot'>[],
  tiles: T[]
): Map<number, T[]> {
  const list = items.map((item) => ({
    timestampMs: new Date(item.timestamp).getTime(),
    slot: item.slot,
  }))
  const placed = new Map<number, T[]>()
  for (const tile of tiles) {
    const at = tilePosition(list, tile.key)
    placed.set(at, [...(placed.get(at) ?? []), tile])
  }
  for (const group of placed.values()) {
    group.sort((a, b) => (keyOlder(b.key, a.key) ? -1 : keyOlder(a.key, b.key) ? 1 : 0))
  }
  return placed
}
