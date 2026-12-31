// Unit tests for where incoming-image tiles sit (src/utils/tileOrder.ts), on the same cases as
// the backend (src-tauri/tests/data/tile_order_cases.json), so the popup and the history agree.
//   node --test scripts/unit/        (or: npm run test:unit)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { tilePosition, placeTiles } from '../../src/utils/tileOrder.ts'

const { cases } = JSON.parse(
  readFileSync(new URL('../../src-tauri/tests/data/tile_order_cases.json', import.meta.url))
)

for (const c of cases) {
  test(`shared case: ${c.name}`, () => {
    const items = c.items.map((i) => ({ timestampMs: i.ts, slot: i.slot }))
    assert.equal(tilePosition(items, c.tile), c.position)
  })
}

const at = (ms) => new Date(ms).toISOString()
const key = (opened, wall, from = 'tablet') => ({ opened_ms: opened, order: [wall, 0, from] })

test('three tiles at the top: newest first', () => {
  const placed = placeTiles(
    [{ timestamp: at(500) }],
    [
      { id: 1, key: key(1000, 1) },
      { id: 2, key: key(1001, 2) },
      { id: 3, key: key(1002, 3) },
    ]
  )
  assert.deepEqual([...placed.keys()], [0])
  assert.deepEqual(
    placed.get(0).map((t) => t.id),
    [3, 2, 1]
  )
})

test('the second arrived first: the first sits below it, the third above', () => {
  const placed = placeTiles(
    [{ timestamp: at(1500), slot: key(1001, 2) }, { timestamp: at(500) }],
    [
      { id: 1, key: key(1000, 1) },
      { id: 3, key: key(1002, 3) },
    ]
  )
  assert.deepEqual(
    placed.get(0).map((t) => t.id),
    [3]
  )
  assert.deepEqual(
    placed.get(1).map((t) => t.id),
    [1]
  )
})

test('two senders interleave by when each copied', () => {
  const placed = placeTiles(
    [{ timestamp: at(500) }],
    [
      { id: 'tablet early', key: key(1000, 100) },
      { id: 'phone', key: key(1001, 200, 'phone') },
      { id: 'tablet late', key: key(1002, 300) },
    ]
  )
  assert.deepEqual(
    placed.get(0).map((t) => t.id),
    ['tablet late', 'phone', 'tablet early']
  )
})

test('a local copy made after the tiles opened stays above them', () => {
  const placed = placeTiles(
    [{ timestamp: at(2000) }, { timestamp: at(500) }],
    [{ id: 1, key: key(1000, 1) }]
  )
  assert.deepEqual([...placed.keys()], [1])
})

test('a landing tile is hidden once an item holds its key', async () => {
  const { sameKey, tilesNotLanded } = await import('../../src/utils/tileOrder.ts')
  const a = { opened_ms: 5, order: [10, 0, 'tab'] }
  const b = { opened_ms: 6 }
  assert.equal(sameKey(a, { opened_ms: 5, order: [10, 0, 'tab'] }), true)
  assert.equal(sameKey(a, { opened_ms: 5, order: [10, 1, 'tab'] }), false)
  assert.equal(sameKey(undefined, b), false)
  assert.equal(sameKey({ opened_ms: 6 }, b), true)
  const tiles = [
    { id: 1, key: a },
    { id: 2, key: b },
  ]
  assert.deepEqual(
    tilesNotLanded([{ slot: { opened_ms: 5, order: [10, 0, 'tab'] } }, {}], tiles).map((t) => t.id),
    [2]
  )
})
