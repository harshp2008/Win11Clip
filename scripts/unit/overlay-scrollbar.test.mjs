// Unit tests for the overlay scrollbar's thumb (src/components/overlayScrollbarGeometry.ts).
//   node --test scripts/unit/        (or: npm run test:unit)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  thumbGeometry,
  scrollTopForDrag,
  MIN_THUMB,
  HIT_WIDTH,
  THICK,
  EDGE,
  THIN,
} from '../../src/components/overlayScrollbarGeometry.ts'

test('no thumb when the content fits', () => {
  assert.equal(thumbGeometry(0, 300, 300, 296), null)
  assert.equal(thumbGeometry(0, 300.5, 300, 296), null) // sub-pixel rounding is not a scroll
  assert.equal(thumbGeometry(0, 600, 300, 0), null)
})

test('thumb size follows the visible share, at least MIN_THUMB', () => {
  assert.deepEqual(thumbGeometry(0, 600, 300, 300), { top: 0, height: 150 })
  const long = thumbGeometry(0, 100000, 300, 300)
  assert.equal(long.height, MIN_THUMB)
})

test('thumb position runs from the top to the bottom of the track', () => {
  assert.equal(thumbGeometry(0, 600, 300, 300).top, 0)
  assert.equal(thumbGeometry(150, 600, 300, 300).top, 75)
  const end = thumbGeometry(300, 600, 300, 300)
  assert.equal(end.top + end.height, 300)
  // Overscroll (elastic scrolling) stays in the track.
  assert.equal(thumbGeometry(-40, 600, 300, 300).top, 0)
  assert.equal(thumbGeometry(400, 600, 300, 300).top, 150)
})

test('dragging the thumb maps its free track onto the scroll range', () => {
  // Track 300, thumb 150: 150 px of free track for a 300 px scroll range.
  assert.equal(scrollTopForDrag(0, 75, 600, 300, 300, 150), 150)
  assert.equal(scrollTopForDrag(100, -500, 600, 300, 300, 150), 0)
  assert.equal(scrollTopForDrag(100, 500, 600, 300, 300, 150), 300)
  assert.equal(scrollTopForDrag(40, 10, 300, 300, 300, 300), 40) // nothing to scroll
})

test('the thick thumb stays inside the 16 px inset the rows keep free', () => {
  assert.ok(EDGE + THICK <= HIT_WIDTH - 2, `thumb reaches ${EDGE + THICK} of ${HIT_WIDTH}`)
})

test("the thumb is out of tao's 5 px edge-resize zone (B50)", () => {
  assert.ok(EDGE >= 6, `edge gap ${EDGE}`)
  assert.ok(THIN >= 3 && THICK > THIN)
})
