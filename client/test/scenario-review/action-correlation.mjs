export function actionKindCode(action) {
  return Number.isInteger(action?.kind) ? action.kind : action?.kind_code;
}

export function actionResultCode(action) {
  return Number.isInteger(action?.result) ? action.result : action?.result_code;
}

export function itemUseAcknowledged(candidate, beforeSequence, expectedItemName) {
  return Number(candidate?.last_action_seq ?? 0) > beforeSequence
    && actionKindCode(candidate?.last_action) === 10
    && candidate?.last_action?.item_name === expectedItemName;
}

export function scriptedCombatItemPreparation(render) {
  return render?.character_state?.mounted === true ? 'dismount' : 'use-item';
}

export function dialogueResponseAcknowledged(candidate, beforeNodeId) {
  return !candidate?.dialogue?.requires_response
    || candidate.dialogue.node_id !== beforeNodeId;
}

export function craftStartUiCommand(action, recipe, items = 1) {
  if (!Number.isInteger(action) || action < 0 || action > 20
    || typeof recipe !== 'string' || recipe.length === 0) {
    throw new Error(`invalid craft UI identity: ${action}/${recipe ?? ''}`);
  }
  // parse_event is the colon-delimited typed UI grammar. Space-delimited
  // movement/debug commands use a separate adapter and are not valid here.
  // `items` is the occupied Combined slot count KmCombined::CombItem checks.
  return `craftstart:${action}:${items}:${recipe}`;
}

export function providerTalkAcknowledged(candidate, beforeSequence, targetId) {
  return Number(candidate?.last_action_seq ?? 0) > beforeSequence
    && actionKindCode(candidate?.last_action) === 3
    && candidate.last_action.target_id === targetId;
}

export function correlatedNavigationDestination(commanded, observed) {
  const validPair = (value) => Array.isArray(value)
    && value.length === 2
    && value.every(Number.isFinite);
  if (validPair(commanded)) return [...commanded];
  if (validPair(observed)) return [...observed];
  return null;
}

// Keep provider dialogue capability sessions single-flight. The initial
// `talk` command owns auto-approach. Once typed authoritative state proves the
// original source range, `talknow` atomically consumes that pending intent and
// sends its one real TalkToNpc even if a paused browser suppressed the Bevy
// frame that would ordinarily finalize the approach.
export function providerTalkRetryCommand({
  elapsedMs,
  withinSourceRange,
  firstSourceRangeSample,
}) {
  // Once the local adapter reaches source talk range it has already emitted
  // exactly one TalkToNpc. A second `talknow` can replace the authoritative
  // TaskDialogueSession while the first node is still crossing the remote
  // browser/server boundary. Because consecutive source dialogue nodes can
  // share the same presentation shape, the resulting stale response is not
  // distinguishable by text and will be rejected by interaction id. Keep the
  // capability single-flight until it either opens or the outer timeout fails.
  if (firstSourceRangeSample) return 'talknow';
  if (withinSourceRange) return null;
  return elapsedMs >= 30_000 && elapsedMs % 30_000 === 0 ? 'talk' : null;
}
