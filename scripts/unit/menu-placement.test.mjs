// Unit tests for the row menu's placement (src/components/clipboard/HistoryItem/menuPlacement.ts).
//   node --test scripts/unit/        (or: npm run test:unit)
// Node 24 runs the .ts module directly (type stripping); nothing to install.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import {
  placeMenu,
  anchorForButton,
  anchorForPointer,
  MENU_MARGIN,
} from '../../src/components/clipboard/HistoryItem/menuPlacement.ts'

const view = { width: 360, height: 480 }
const menu = { width: 200, height: 100 }
const rect = (left, top, width, height) => ({
  left,
  top,
  right: left + width,
  bottom: top + height,
  width,
  height,
})

function inside(p, m = menu, v = view) {
  assert.ok(p.x >= MENU_MARGIN, `left ${p.x}`)
  assert.ok(p.y >= MENU_MARGIN, `top ${p.y}`)
  assert.ok(p.x + m.width <= v.width - MENU_MARGIN, `right ${p.x + m.width}`)
  assert.ok(p.y + m.height <= v.height - MENU_MARGIN, `bottom ${p.y + m.height}`)
}

test('opens below the button when there is room', () => {
  const button = rect(320, 100, 28, 28)
  const p = placeMenu(anchorForButton(button, rect(10, 94, 340, 60), 200), menu, view)
  assert.equal(p.side, 'below')
  assert.equal(p.y, 130)
  assert.equal(p.x, 148) // right-aligned with the button
  inside(p)
})

test('flips above the whole row near the bottom, without covering it', () => {
  const row = rect(10, 400, 340, 70)
  const button = rect(320, 406, 28, 28)
  const p = placeMenu(anchorForButton(button, row, 200), menu, view)
  assert.equal(p.side, 'above')
  assert.equal(p.y + menu.height, row.top - 2)
  inside(p)
})

test('a row cut off by the bottom edge (the old bug): still whole and inside', () => {
  // The old code put the menu's bottom at the button's bottom + 2 = 522: 42 px cut off.
  const row = rect(10, 440, 340, 90)
  const button = rect(320, 446, 28, 28)
  const p = placeMenu(anchorForButton(button, row, 200), menu, view)
  inside(p)
})

test('a row scrolled above the top edge: pushed inside', () => {
  const row = rect(10, -60, 340, 70)
  const button = rect(320, -54, 28, 28)
  const p = placeMenu(anchorForButton(button, row, 200), menu, view)
  inside(p)
})

test('right-click near each corner stays inside', () => {
  for (const [x, y] of [
    [2, 2],
    [358, 2],
    [2, 478],
    [358, 478],
    [180, 470],
    [355, 240],
  ]) {
    inside(placeMenu(anchorForPointer(x, y), menu, view))
  }
})

test('right-click near the bottom opens above the pointer', () => {
  const p = placeMenu(anchorForPointer(300, 450), menu, view)
  assert.equal(p.side, 'above')
  assert.equal(p.y + menu.height, 450)
  assert.equal(p.x, 360 - 200 - MENU_MARGIN) // shifted left
})

test('a window smaller than the menu: kept at the top-left margin', () => {
  const p = placeMenu(anchorForPointer(50, 50), menu, { width: 150, height: 80 })
  assert.equal(p.x, MENU_MARGIN)
  assert.equal(p.y, MENU_MARGIN)
})
