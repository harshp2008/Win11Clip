/**
 * Symbol Service
 * Provides static data for symbols and special characters
 */
import symbolsData from '../data/symbols.json'

/** One symbol of src/data/symbols.json. */
export interface SymbolItem {
  char: string
  name: string
  category: string
  keywords: string[]
}

const SYMBOL_CATEGORIES = [
  'General Punctuation',
  'Technical Symbols',
  'Currency Symbols',
  'Latin Symbols',
  'Letterlike Symbols',
  'Greek Symbols',
  'Math Symbols',
  'Geometric Symbols',
  'Dingbats',
  'Arrows',
  'Box Drawing',
  'Block Elements',
  'Miscellaneous Symbols',
  'Musical Symbols',
] as const

/** One of the symbol categories. */
export type SymbolCategory = (typeof SYMBOL_CATEGORIES)[number]

// prettier-ignore
const SYMBOLS: SymbolItem[] = symbolsData as SymbolItem[]

/**
 * Symbols in a category ('All' or none for every one) matching a search on name, character
 * or keyword.
 */
export function getSymbols(category?: string | null, searchQuery?: string): SymbolItem[] {
  let filtered = SYMBOLS

  if (category && category !== 'All') {
    filtered = filtered.filter((s) => s.category === category)
  }

  if (searchQuery) {
    const query = searchQuery.toLowerCase()
    filtered = filtered.filter(
      (s) =>
        s.name.toLowerCase().includes(query) ||
        s.char.includes(query) ||
        s.keywords.some((k) => k.toLowerCase().includes(query))
    )
  }

  return filtered
}

/** The symbol categories, in strip order. */
export function getSymbolCategories(): string[] {
  return [...SYMBOL_CATEGORIES]
}
