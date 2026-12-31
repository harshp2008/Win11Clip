/**
 * The words on an incoming-image tile (ClipsyncPendingTile.tsx). clipsync's feed has no byte
 * progress in version 1, so the tile says which phase the image is in; a failed tile says why,
 * in plain words, from clipsync's reason (clipsync-lab docs/design/incoming-feed-readers.md).
 */

/** The arriving tile's line for clipsync's phase. */
export function tilePhase(phase: string | null, from: string): string {
  switch (phase) {
    case 'sending':
      return `${from} is sending it`
    case 'writing':
    case 'arrived':
      return 'Almost here'
    case 'forwarding':
    default:
      // Also an older clipsync that does not say, and a phase added later.
      return 'On its way'
  }
}

/** The failed tile's second line for clipsync's reason. */
export function tileFailure(reason: string | null, from: string): string {
  switch (reason) {
    case 'superseded':
      return 'A newer copy from another device came first.'
    case 'rejected':
      return 'clipsync refused it. Copy it again on that device.'
    case 'too_large':
      return 'It is too large for clipsync to send.'
    case 'undecryptable':
    case 'invalid':
      return 'It could not be read. Copy it again on that device.'
    case 'write_failed':
      return 'It could not be put on the clipboard.'
    case 'receive_off':
      return `Receiving from ${from} is off in clipsync.`
    case 'paused':
      return 'clipsync is paused.'
    case 'clipsync_restarted':
      return 'clipsync restarted. It may still come.'
    case 'clipsync_gone':
      return 'clipsync stopped while it was on its way.'
    case 'no_frame':
    case 'timed_out':
    case 'timeout':
      return `It took too long. Copy it again on ${from}.`
    default:
      return `Copy it again on ${from} to resend it.`
  }
}
