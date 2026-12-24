/**
 * Symbol Picker Hook
 * Manages symbol state, search, and recently used symbols
 */
import { useState, useMemo, useCallback, useEffect } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { isShiftHeld } from '../utils/shiftState'
import { getSymbols, getSymbolCategories, type SymbolItem } from '../services/symbolService'

const RECENT_SYMBOLS_KEY = 'win11_clipboard_recent_symbols'
const MAX_RECENT_SYMBOLS = 24

function readRecent(): SymbolItem[] {
  try {
    const stored = localStorage.getItem(RECENT_SYMBOLS_KEY)
    if (stored) {
      return JSON.parse(stored) as SymbolItem[]
    }
  } catch (e) {
    console.error('Failed to load recent symbols', e)
  }
  return []
}

/** The symbols tab's state: search, category, recently used and the symbols to show. */
export function useSymbolPicker() {
  const [searchQuery, setSearchQuery] = useState('')
  const [selectedCategory, setSelectedCategory] = useState<string | null>(null)

  const [recentSymbols, setRecentSymbols] = useState<SymbolItem[]>(readRecent)

  // The shown list is refreshed when the popup is shown again, not after each paste: the
  // popup stays open while picking and the grid must not move under the pointer.
  useEffect(() => {
    const unlisten = listen('window-shown', () => setRecentSymbols(readRecent()))
    return () => {
      unlisten.then((u) => u())
    }
  }, [])

  const categories = useMemo(() => getSymbolCategories(), [])

  // Filtered symbols
  const filteredSymbols = useMemo(() => {
    return getSymbols(selectedCategory, searchQuery)
  }, [selectedCategory, searchQuery])

  // Paste a symbol (the popup stays open, see useEmojiPicker). Shift pastes into a terminal.
  const pasteSymbol = useCallback(async (symbol: SymbolItem) => {
    try {
      await invoke('paste_text', { text: symbol.char, hideWindow: false, shiftHeld: isShiftHeld() })
      const filtered = readRecent().filter((s) => s.char !== symbol.char)
      localStorage.setItem(
        RECENT_SYMBOLS_KEY,
        JSON.stringify([symbol, ...filtered].slice(0, MAX_RECENT_SYMBOLS))
      )
    } catch (err) {
      console.error('Failed to paste symbol:', err)
    }
  }, [])

  return {
    searchQuery,
    setSearchQuery,
    selectedCategory,
    setSelectedCategory,
    categories,
    filteredSymbols,
    recentSymbols,
    pasteSymbol,
  }
}
