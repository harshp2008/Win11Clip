// The words on incoming-image tiles (src/utils/tileText.ts).
//   node --test scripts/unit/        (or: npm run test:unit)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { tilePhase, tileFailure } from '../../src/utils/tileText.ts'

test('each phase has its line; unknown and missing phases read as on its way', () => {
  assert.equal(tilePhase('sending', 'Tablet'), 'Tablet is sending it')
  assert.equal(tilePhase('forwarding', 'Tablet'), 'On its way')
  assert.equal(tilePhase('writing', 'Tablet'), 'Almost here')
  assert.equal(tilePhase('arrived', 'Tablet'), 'Almost here')
  assert.equal(tilePhase(null, 'Tablet'), 'On its way')
  assert.equal(tilePhase('uploading-v2', 'Tablet'), 'On its way')
})

test('every reason clipsync sends has plain words, and an unknown one still says something', () => {
  const reasons = ['superseded', 'rejected', 'too_large', 'undecryptable', 'invalid',
    'write_failed', 'receive_off', 'paused', 'no_frame', 'clipsync_restarted',
    'clipsync_gone', 'timeout', null, 'something-new']
  const lines = reasons.map((r) => tileFailure(r, 'Pixel'))
  for (const line of lines) {
    assert.ok(line.length > 10 && line.length <= 60, line)
    assert.ok(!line.includes('_'), line)
  }
  assert.equal(tileFailure('something-new', 'Pixel'), 'Copy it again on Pixel to resend it.')
})
