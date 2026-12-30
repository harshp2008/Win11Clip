/**
 * The symbols tab: search, categories, recently used and the symbol grid.
 */
import { useState, useCallback, memo, useRef } from 'react'
import { Grid, useGridRef } from 'react-window'
import { clsx } from 'clsx'
import { Clock } from 'lucide-react'
import { useSymbolPicker } from '../../hooks/useSymbolPicker'
import { SearchBar } from '../common/SearchBar'
import { SectionHeader } from '../common/SectionHeader'
import type { SymbolItem } from '../../services/symbolService'

import { PickerLayout } from '../common/PickerLayout'
import { OverlayScrollbar } from '../OverlayScrollbar'
import { CategoryStrip } from '../common/CategoryStrip'
import { useResponsiveGrid } from '../../hooks/useResponsiveGrid'
import { useKeyboardNavigation } from '../../hooks/useKeyboardNavigation'

/** Size of each symbol cell */
const CELL_SIZE = 40
/** Padding inside the grid container */
// 16, the overlay scrollbar's strip (OverlayScrollbar.tsx), on both sides.
const GRID_PADDING = 16

interface SymbolCellProps {
  symbol: SymbolItem
  onSelect: (symbol: SymbolItem) => void
  onHover?: (symbol: SymbolItem | null) => void
  tabIndex?: number
  'data-main-index'?: number
  'data-recent-index'?: number
  onKeyDown?: (e: React.KeyboardEvent) => void
  onItemFocus?: () => void
}

/** Individual symbol cell - memoized for performance */
const SymbolCell = memo(function SymbolCell({
  symbol,
  onSelect,
  onHover,
  tabIndex = -1,
  'data-main-index': mainIndex,
  'data-recent-index': recentIndex,
  onKeyDown,
  onItemFocus,
}: SymbolCellProps) {
  return (
    <button
      onClick={() => onSelect(symbol)}
      onMouseEnter={() => onHover?.(symbol)}
      onMouseLeave={() => onHover?.(null)}
      onFocus={() => {
        onItemFocus?.()
        onHover?.(symbol)
      }}
      onBlur={() => onHover?.(null)}
      onKeyDown={onKeyDown}
      tabIndex={tabIndex}
      data-main-index={mainIndex}
      data-recent-index={recentIndex}
      className={clsx(
        'flex items-center justify-center',
        'w-full h-full text-xl',
        'rounded-md transition-transform duration-100',
        'hover:bg-win11Light-bg-tertiary dark:hover:bg-win11-bg-card-hover',
        'hover:scale-110 transform-gpu hover:will-change-transform',
        'focus:outline-none focus-visible:ring-2 focus-visible:ring-win11-bg-accent'
      )}
      title={symbol.name}
    >
      {symbol.char}
    </button>
  )
})

interface SymbolGridData {
  symbols: SymbolItem[]
  onSelect: (symbol: SymbolItem) => void
  onHover: (symbol: SymbolItem | null) => void
  focusedIndex: number
  onKeyDown: (e: React.KeyboardEvent, index: number) => void
  onItemFocus: (index: number) => void
  columnCount: number
  columnWidth: number
}

function SymbolGridCell({
  columnIndex,
  rowIndex,
  style,
  symbols,
  onSelect,
  onHover,
  focusedIndex,
  onKeyDown,
  onItemFocus,
  columnCount,
  columnWidth,
  ariaAttributes,
}: {
  columnIndex: number
  rowIndex: number
  style: React.CSSProperties
  ariaAttributes: React.AriaAttributes
} & SymbolGridData) {
  const index = rowIndex * columnCount + columnIndex
  if (index >= symbols.length) {
    return <></>
  }

  const symbol = symbols[index]
  const isFocused = index === focusedIndex

  return (
    <div
      {...ariaAttributes}
      style={{
        ...style,
        left: Number(style.left) + GRID_PADDING,
        width: columnWidth,
        height: CELL_SIZE,
        padding: 4,
      }}
    >
      <SymbolCell
        symbol={symbol}
        onSelect={onSelect}
        onHover={onHover}
        tabIndex={isFocused ? 0 : -1}
        data-main-index={index}
        onKeyDown={(e) => onKeyDown(e, index)}
        onItemFocus={() => onItemFocus(index)}
      />
    </div>
  )
}

export interface SymbolPickerProps {
  /** The popup stays open after a paste (the keep-open setting). */
  keepOpen?: boolean
  isDark: boolean
  opacity: number
}

export function SymbolPicker({ isDark, opacity, keepOpen = true }: SymbolPickerProps) {
  const {
    searchQuery,
    setSearchQuery,
    selectedCategory,
    setSelectedCategory,
    categories,
    filteredSymbols,
    recentSymbols,
    pasteSymbol,
  } = useSymbolPicker()

  const [hoveredSymbol, setHoveredSymbol] = useState<SymbolItem | null>(null)

  // Use shared hook for sizing
  const { containerRef, dimensions } = useResponsiveGrid()

  const gridRef = useGridRef(null)
  const recentGridRef = useRef<HTMLDivElement>(null)
  const mainGridContainerRef = useRef<HTMLDivElement>(null)

  // Roving tabindex states
  const [recentFocusedIndex, setRecentFocusedIndex] = useState(0)
  const [mainFocusedIndex, setMainFocusedIndex] = useState(0)
  const [categoryFocusedIndex, setCategoryFocusedIndex] = useState(0)

  const handleSearchChange = useCallback(
    (val: string) => {
      setSearchQuery(val)
      setRecentFocusedIndex(0)
      setMainFocusedIndex(0)
    },
    [setSearchQuery]
  )

  const handleCategorySelect = useCallback(
    (category: string | null) => {
      setSelectedCategory(category)
      setRecentFocusedIndex(0)
      setMainFocusedIndex(0)
    },
    [setSelectedCategory]
  )

  // Handle symbol selection
  const handleSelect = useCallback(
    (symbol: SymbolItem) => {
      pasteSymbol(symbol)
    },
    [pasteSymbol]
  )

  // Calculate grid dimensions
  const innerWidth = Math.max(0, dimensions.width - GRID_PADDING * 2)
  const columnCount = Math.max(1, Math.floor(innerWidth / CELL_SIZE))
  const columnWidth = columnCount > 0 ? innerWidth / columnCount : CELL_SIZE
  const rowCount = Math.ceil(filteredSymbols.length / columnCount)
  const recentColumnCount = 10

  // Use shared hook for keyboard navigation
  const handleMainGridKeyDown = useKeyboardNavigation({
    items: filteredSymbols,
    columnCount,
    onSelect: handleSelect,
    setFocusedIndex: setMainFocusedIndex,
    gridRef,
    containerRef: mainGridContainerRef,
    dataAttributeName: 'data-main-index',
  })

  const handleRecentKeyDown = useKeyboardNavigation({
    items: recentSymbols.slice(0, 16),
    columnCount: recentColumnCount,
    onSelect: handleSelect,
    setFocusedIndex: setRecentFocusedIndex,
    containerRef: recentGridRef,
    dataAttributeName: 'data-recent-index',
  })

  return (
    <PickerLayout
      header={
        <SearchBar
          value={searchQuery}
          onChange={handleSearchChange}
          placeholder="Search symbols..."
          isDark={isDark}
          opacity={opacity}
        />
      }
      subHeader={
        <>
          {/* Recent symbols */}
          {!searchQuery && !selectedCategory && recentSymbols.length > 0 && (
            <div className="px-3 pb-2 flex-shrink-0">
              <div className="mb-1.5">
                <SectionHeader icon={<Clock size={12} />} label="Recently used" />
              </div>
              <div ref={recentGridRef} className="flex flex-wrap gap-1">
                {recentSymbols.slice(0, 16).map((symbol, index) => (
                  <div key={`recent-${symbol.char}-${index}`} className="w-8 h-8">
                    <SymbolCell
                      symbol={symbol}
                      onSelect={handleSelect}
                      onHover={setHoveredSymbol}
                      tabIndex={index === recentFocusedIndex ? 0 : -1}
                      data-main-index={index}
                      data-recent-index={index}
                      onKeyDown={(e) => handleRecentKeyDown(e, index)}
                      onItemFocus={() => setRecentFocusedIndex(index)}
                    />
                  </div>
                ))}
              </div>
            </div>
          )}

          {/* Categories */}
          {!searchQuery && (
            <CategoryStrip
              categories={categories}
              selectedCategory={selectedCategory}
              onSelectCategory={handleCategorySelect}
              focusedIndex={categoryFocusedIndex}
              setFocusedIndex={setCategoryFocusedIndex}
              isDark={isDark}
              opacity={opacity}
            />
          )}
        </>
      }
      footer={
        hoveredSymbol ? (
          <>
            <span className="text-xl">{hoveredSymbol.char}</span>
            <span className="text-xs dark:text-win11-text-secondary text-win11Light-text-secondary truncate">
              {hoveredSymbol.name}
            </span>
          </>
        ) : (
          <span className="text-xs dark:text-win11-text-tertiary text-win11Light-text-secondary">
            {keepOpen ? 'Click to paste • window stays open' : 'Click to paste'}
          </span>
        )
      }
    >
      {/* Symbol grid */}
      <div ref={containerRef} className="h-full w-full">
        {filteredSymbols.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-full py-8">
            <p className="text-sm dark:text-win11-text-secondary text-win11Light-text-secondary">
              No symbols found
            </p>
          </div>
        ) : (
          dimensions.width > 0 &&
          dimensions.height > 0 && (
            <div
              ref={mainGridContainerRef}
              className="relative"
              role="grid"
              aria-label="Symbol grid"
              style={{ height: dimensions.height }}
            >
              <Grid<SymbolGridData>
                gridRef={gridRef}
                columnCount={columnCount}
                columnWidth={columnWidth}
                rowCount={rowCount}
                rowHeight={CELL_SIZE}
                defaultHeight={dimensions.height}
                defaultWidth={dimensions.width}
                className="scrollbar-overlay"
                style={{ overflowX: 'hidden', overflowY: 'scroll' }}
                cellProps={{
                  symbols: filteredSymbols,
                  onSelect: handleSelect,
                  onHover: setHoveredSymbol,
                  focusedIndex: mainFocusedIndex,
                  onKeyDown: handleMainGridKeyDown,
                  onItemFocus: setMainFocusedIndex,
                  columnCount,
                  columnWidth,
                }}
                cellComponent={SymbolGridCell}
              />
              <OverlayScrollbar host={mainGridContainerRef} isDark={isDark} />
            </div>
          )
        )}
      </div>
    </PickerLayout>
  )
}
