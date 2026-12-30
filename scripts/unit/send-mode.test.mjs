// Unit tests for the hold-Ctrl-to-send state (src/utils/sendMode.ts), Send flow B.
//   node --test scripts/unit/        (or: npm run test:unit)
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { SendModeTracker, isSendGesture, CUE_DELAY_MS } from '../../src/utils/sendMode.ts'

// Fake timers: run() fires the pending one, as if CUE_DELAY_MS had passed.
function fakeTimers() {
  const pending = new Map()
  let next = 1
  return {
    timers: {
      set: (run, ms) => {
        const id = next++
        pending.set(id, { run, ms })
        return id
      },
      clear: (id) => pending.delete(id),
    },
    run() {
      const all = [...pending.values()]
      pending.clear()
      for (const t of all) t.run()
      return all.map((t) => t.ms)
    },
    get count() {
      return pending.size
    },
  }
}

function setup() {
  const clock = fakeTimers()
  const changes = []
  const tracker = new SendModeTracker((held) => changes.push(held), clock.timers)
  const mods = (ctrl, extra = {}) => ({ ctrlKey: ctrl, altKey: false, metaKey: false, ...extra })
  const ev = {
    ctrlDown: () => tracker.observe({ type: 'keydown', key: 'Control', ...mods(true) }),
    ctrlUp: () => tracker.observe({ type: 'keyup', key: 'Control', ...mods(false) }),
    key: (key, ctrl = true) => tracker.observe({ type: 'keydown', key, ...mods(ctrl) }),
    move: (ctrl, extra) => tracker.observe({ type: 'pointermove', ...mods(ctrl, extra) }),
  }
  return { clock, changes, tracker, ev }
}

test('the send gesture is Ctrl without Alt or Super; Shift does not matter', () => {
  const m = (ctrlKey, altKey = false, metaKey = false) => ({ ctrlKey, altKey, metaKey })
  assert.equal(isSendGesture(m(true)), true)
  assert.equal(isSendGesture(m(false)), false)
  assert.equal(isSendGesture(m(true, true)), false, 'Ctrl+Alt (the Ctrl+Alt+V shortcut)')
  assert.equal(isSendGesture(m(true, false, true)), false, 'Ctrl+Super')
  assert.equal(isSendGesture({ ...m(true), shiftKey: true }), true, 'Ctrl+Shift')
})

test('holding Ctrl shows the cue after the delay, releasing hides it', () => {
  const { clock, changes, tracker, ev } = setup()
  ev.ctrlDown()
  assert.equal(tracker.held, false, 'not at once')
  assert.deepEqual(clock.run(), [CUE_DELAY_MS])
  assert.equal(tracker.held, true)
  ev.ctrlUp()
  assert.equal(tracker.held, false)
  assert.deepEqual(changes, [true, false])
})

test('a quick tap of Ctrl never shows the cue', () => {
  const { clock, changes, ev } = setup()
  ev.ctrlDown()
  ev.ctrlUp()
  assert.equal(clock.count, 0, 'the timer is cancelled')
  assert.deepEqual(clock.run(), [])
  assert.deepEqual(changes, [])
})

test('Ctrl+F (a shortcut) hides the cue for the rest of that hold', () => {
  const { clock, changes, tracker, ev } = setup()
  ev.ctrlDown()
  ev.key('f')
  clock.run()
  assert.equal(tracker.held, false, 'Ctrl+F before the delay: no cue')
  ev.move(true)
  clock.run()
  assert.equal(tracker.held, false, 'still held, still no cue')
  ev.ctrlUp()
  ev.ctrlDown()
  clock.run()
  assert.equal(tracker.held, true, 'a new hold shows it again')
  ev.key('a')
  assert.equal(tracker.held, false, 'Ctrl+A while the cue shows hides it')
  assert.deepEqual(changes, [true, false])
})

test('arrow keys and Enter keep the cue (choosing a row for Ctrl+Enter)', () => {
  const { clock, tracker, ev } = setup()
  ev.ctrlDown()
  clock.run()
  for (const key of ['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', 'Shift']) {
    ev.key(key)
    assert.equal(tracker.held, true, key)
  }
})

test('key repeat of Ctrl does not restart the delay', () => {
  const { clock, tracker, ev } = setup()
  ev.ctrlDown()
  ev.ctrlDown()
  ev.ctrlDown()
  assert.equal(clock.count, 1)
  clock.run()
  assert.equal(tracker.held, true)
  ev.ctrlDown()
  assert.equal(clock.count, 0)
})

test('Ctrl already down at the show (Ctrl+Alt+V): a pointer move with Ctrl brings the cue', () => {
  const { clock, tracker, ev } = setup()
  ev.move(true, { altKey: true })
  clock.run()
  assert.equal(tracker.held, false, 'Ctrl+Alt still down: no cue')
  ev.move(true)
  clock.run()
  assert.equal(tracker.held, true, 'Alt released, Ctrl still down')
  ev.move(false)
  assert.equal(tracker.held, false, 'a move without Ctrl (its keyup went elsewhere)')
})

test('blur or hide forgets Ctrl, the keyup may never come', () => {
  const { clock, changes, tracker, ev } = setup()
  ev.ctrlDown()
  clock.run()
  tracker.reset()
  assert.equal(tracker.held, false)
  ev.ctrlDown()
  tracker.reset()
  assert.equal(clock.count, 0, 'a pending cue is cancelled too')
  assert.deepEqual(changes, [true, false])
})

test('WebKitGTK: the keyup of Ctrl says ctrlKey true, and still ends the hold', () => {
  const { clock, tracker } = setup()
  // GDK's state is from before the event: Ctrl's own keydown may say ctrlKey false, its keyup
  // ctrlKey true (seen in the nested shell, 2026-12-30).
  tracker.observe({ type: 'keydown', key: 'Control', ctrlKey: false, altKey: false, metaKey: false })
  clock.run()
  assert.equal(tracker.held, true, 'the keydown of Ctrl starts the hold')
  tracker.observe({ type: 'keyup', key: 'Control', ctrlKey: true, altKey: false, metaKey: false })
  assert.equal(tracker.held, false, 'the keyup of Ctrl ends it')
  tracker.observe({ type: 'keydown', key: 'Control', ctrlKey: true, altKey: true, metaKey: false })
  clock.run()
  assert.equal(tracker.held, false, 'Ctrl pressed with Alt down: no cue')
})
