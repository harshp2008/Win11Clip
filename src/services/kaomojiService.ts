/**
 * The kaomoji list (src/data/kaomojis.json), its categories and search.
 */
import type { Kaomoji } from '../types/clipboard'

import kaomojisData from '../data/kaomojis.json'

/** The kaomoji categories, in the order the category strip shows them. */
export const KAOMOJI_CATEGORIES = [
  'Happy',
  'Sad',
  'Angry',
  'Love',
  'Confused',
  'Surprised',
  'Action',
  'Greetings',
  'Sleeping',
  'Apology',
  'Magic',
  'Dancing',
  'Food',
  'Music',
  'Study',
  'Cats',
  'Bears',
  'Dogs',
  'Rabbits',
  'Friends',
  'Skeptical',
  'Cute',
  'Shy',
  'Sympathy',
] as const

/** One of KAOMOJI_CATEGORIES. */
export type KaomojiCategory = (typeof KAOMOJI_CATEGORIES)[number]

const KAOMOJI_LIST: Kaomoji[] = kaomojisData as Kaomoji[]

/** Kaomojis in a category and/or matching a search; the user's own come first. */
export function getKaomojis(
  category?: string | null,
  search?: string,
  customList: Kaomoji[] = []
): Kaomoji[] {
  // The user's own kaomojis first, then the built-in list.
  let list = [...customList, ...KAOMOJI_LIST]

  if (category && category !== 'All') {
    list = list.filter((k) => k.category === category)
  }

  if (search) {
    const term = search.toLowerCase()
    list = list.filter(
      (k) =>
        k.text.toLowerCase().includes(term) ||
        k.keywords.some((key) => key.includes(term)) ||
        k.category.toLowerCase().includes(term)
    )
  }

  return list
}
