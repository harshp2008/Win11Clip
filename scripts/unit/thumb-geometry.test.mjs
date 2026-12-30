// Unit tests for the image row's frame (src/components/clipboard/HistoryItem/thumbGeometry.ts).
//   node --test scripts/unit/        (or: npm run test:unit)
// The table is the layout spec's (docs/design/layout-spec-2026-12.md), at its 274 px frame.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  thumbGeometry,
  imageCardHeight,
  FRAME_WIDTH,
} from '../../src/components/clipboard/HistoryItem/thumbGeometry.ts'

const SPEC = [
  // picture, alpha, card h, frame h, shown w x h, mode, behind
  ['555 x 669 (Harsh)', 555, 669, false, 134, 96, 80, 96, 'contain', 'blur'],
  ['1920 x 1080', 1920, 1080, false, 134, 96, 171, 96, 'contain', 'blur'],
  ['1500 x 500', 1500, 500, false, 129, 91, 274, 91, 'fill', 'blur'],
  ['1000 x 400', 1000, 400, false, 134, 96, 274, 96, 'cover', null],
  ['2000 x 200', 2000, 200, false, 78, 40, 274, 27, 'contain', 'blur'],
  ['16 x 16', 16, 16, false, 78, 40, 32, 32, 'contain', 'surface'],
  ['600 x 600 with alpha', 600, 600, true, 134, 96, 96, 96, 'contain', 'surface'],
  ['8000 x 6000', 8000, 6000, false, 134, 96, 128, 96, 'contain', 'blur'],
]

for (const [name, w, h, alpha, card, frame, shownW, shownH, mode, behind] of SPEC) {
  test(`spec table: ${name}`, () => {
    const g = thumbGeometry(w, h, alpha, 274)
    assert.equal(g.frameHeight, frame)
    assert.equal(imageCardHeight(g.frameHeight), card)
    assert.deepEqual([g.width, g.height], [shownW, shownH])
    assert.equal(g.mode, mode)
    assert.equal(g.backdrop, behind)
  })
}

test('only tiny pictures are pixelated', () => {
  assert.equal(thumbGeometry(16, 16).pixelated, true)
  assert.equal(thumbGeometry(134, 48).pixelated, true) // exactly 2x fits the frame
  assert.equal(thumbGeometry(555, 669).pixelated, false)
})

test('cover crops at most 20 %', () => {
  for (const aspect of [2.25, 2.5, 2.75]) {
    const g = thumbGeometry(Math.round(aspect * 400), 400)
    assert.equal(g.mode, 'cover')
    const shownH = FRAME_WIDTH / aspect
    assert.ok(1 - 96 / shownH <= 0.2 + 1e-9, `aspect ${aspect} crops ${1 - 96 / shownH}`)
  }
})

test('at the 270 px frame the row starts with (it then measures its own)', () => {
  assert.equal(FRAME_WIDTH, 270)
  assert.deepEqual(
    [thumbGeometry(1500, 500).frameHeight, thumbGeometry(1500, 500).mode],
    [90, 'fill']
  )
  assert.equal(thumbGeometry(1920, 1080).width, 171)
  assert.equal(thumbGeometry(2000, 200).height, 27)
  // A wider popup: the same picture gets a wider, still-full frame.
  assert.deepEqual([thumbGeometry(1500, 500, false, 330).frameHeight], [96])
})

test('a zero size does not divide by zero', () => {
  const g = thumbGeometry(0, 0)
  assert.ok(Number.isFinite(g.frameHeight) && g.frameHeight >= 40)
})
