/**
 * Where a row's menu goes, so that it is always whole inside the popup (Harsh, 24 Dec: the menu
 * was cut off at the panel's bottom edge). Pure, so it is unit tested
 * (scripts/unit/menu-placement.test.mjs) without a browser.
 *
 * The menu opens below its anchor. If it does not fit there, it flips above the anchor; if it
 * fits neither way (a tiny window), it is pushed inside. Sideways it starts at `preferX` and is
 * shifted left or right to stay inside. The popup window itself is kept on the screen by
 * spawn-at's margin, so inside the popup is inside the screen.
 */

export interface MenuAnchor {
  /** The menu's top when it opens below (the "…" button's bottom, or the pointer). */
  below: number
  /** The menu's bottom when it opens above (the row's top, or the pointer). */
  above: number
  /** The preferred left edge. */
  preferX: number
}

export interface MenuPlace {
  x: number
  y: number
  /** Which way it opened, for tests and logs. */
  side: 'below' | 'above' | 'inside'
}

export const MENU_MARGIN = 6

export function placeMenu(
  anchor: MenuAnchor,
  menu: { width: number; height: number },
  view: { width: number; height: number },
  margin = MENU_MARGIN
): MenuPlace {
  const maxX = view.width - menu.width - margin
  const x = Math.max(margin, Math.min(anchor.preferX, maxX))
  const maxY = view.height - menu.height - margin

  const belowY = anchor.below
  if (belowY >= margin && belowY <= maxY) return { x, y: belowY, side: 'below' }
  const aboveY = anchor.above - menu.height
  if (aboveY >= margin && aboveY <= maxY) return { x, y: aboveY, side: 'above' }
  // Neither fits whole (the anchor is off the visible part, or the window is too small):
  // the side with more room, pushed inside.
  const roomBelow = view.height - anchor.below
  const wanted = roomBelow >= anchor.above ? belowY : aboveY
  return { x, y: Math.max(margin, Math.min(wanted, maxY)), side: 'inside' }
}

/** For the "…" button: below the button, or above the whole row. */
export function anchorForButton(button: DOMRect, row: DOMRect, menuWidth: number): MenuAnchor {
  return { below: button.bottom + 2, above: row.top - 2, preferX: button.right - menuWidth }
}

/** For a right-click: below the pointer, or above it. */
export function anchorForPointer(x: number, y: number): MenuAnchor {
  return { below: y, above: y, preferX: x }
}
