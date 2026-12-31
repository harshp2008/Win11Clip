// The clipsync link as the windows read it (src/utils/clipsyncLink.ts); the backend's rules are
// in src-tauri/src/user_settings.rs and tested in src-tauri/tests/clipsync_link.rs.
//   node --test scripts/unit/        (or: npm run test:unit)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { isClipsyncLinked, followsClipsyncFeed, linkSummary } from '../../src/utils/clipsyncLink.ts'

const s = (linked, show = true, tell = true) => ({
  clipsync_linked: linked,
  show_clipsync_activity: show,
  tell_clipsync_about_pastes: tell,
})

test('linked follows the setting; a file from before the link keeps its setup', () => {
  assert.equal(isClipsyncLinked(s(true)), true)
  assert.equal(isClipsyncLinked(s(false)), false)
  assert.equal(isClipsyncLinked(s(null)), true)
  assert.equal(isClipsyncLinked(s(null, false, false)), false)
})

test('the feed (tiles, send) needs the link and the activity switch', () => {
  assert.equal(followsClipsyncFeed(s(true)), true)
  assert.equal(followsClipsyncFeed(s(true, false)), false)
  assert.equal(followsClipsyncFeed(s(false)), false)
})

test('one plain line for every state', () => {
  const running = { found: 'running', name: 'Laptop', devices: 2, online: 1, tiles: true }
  assert.equal(linkSummary({ linked: false, ...running }), 'clipsync is running on this computer.')
  assert.equal(linkSummary({ linked: true, ...running }), 'Connected. 2 other devices, 1 online.')
  assert.equal(
    linkSummary({ linked: true, ...running, devices: 1, online: 0, tiles: false }),
    'Connected. 1 other device, 0 online. Update clipsync to see images on their way.'
  )
  assert.equal(
    linkSummary({ linked: false, found: 'stopped', service: true }),
    'clipsync is installed but not running.'
  )
  assert.match(linkSummary({ linked: true, found: 'stopped', service: true }), /not running/)
  assert.match(linkSummary({ linked: false, found: 'absent' }), /works without it/)
})
