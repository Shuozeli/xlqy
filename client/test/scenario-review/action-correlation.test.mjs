import assert from 'node:assert/strict';
import test from 'node:test';

import {
  actionKindCode,
  actionResultCode,
  correlatedNavigationDestination,
  craftStartUiCommand,
  dialogueResponseAcknowledged,
  itemUseAcknowledged,
  providerTalkAcknowledged,
  providerTalkRetryCommand,
  scriptedCombatItemPreparation,
} from './action-correlation.mjs';

test('browser action observations preserve readable labels and numeric correlation codes', () => {
  // Arrange
  const action = {
    kind: 'basic_attack',
    kind_code: 1,
    result: 'accepted',
    result_code: 1,
  };

  // Act
  const kind = actionKindCode(action);
  const result = actionResultCode(action);

  // Assert
  assert.equal(kind, 1);
  assert.equal(result, 1);
});

test('NPC navigation keeps the correlated walk target over stale prior-map state', () => {
  assert.deepEqual(
    correlatedNavigationDestination([22044, 15604], [27244, 843]),
    [22044, 15604],
  );
  assert.deepEqual(correlatedNavigationDestination(null, [3898, 9179]), [3898, 9179]);
  assert.equal(correlatedNavigationDestination(null, null), null);
});

test('craft start uses the core colon-delimited typed UI grammar', () => {
  assert.equal(craftStartUiCommand(9, '香皂'), 'craftstart:9:1:香皂');
  assert.equal(craftStartUiCommand(9, '香皂', 3), 'craftstart:9:3:香皂');
  assert.throws(() => craftStartUiCommand(21, '香皂'), /invalid craft UI identity/);
  assert.throws(() => craftStartUiCommand(9, ''), /invalid craft UI identity/);
});

test('a delayed recovery response cannot acknowledge a scripted combat item', () => {
  const delayedRecovery = {
    last_action_seq: 42,
    last_action: {
      kind: 10,
      result: 1,
      item_name: '红升散',
    },
  };
  assert.equal(itemUseAcknowledged(delayedRecovery, 41, '凤烛'), false);
});

test('the exact server item identity acknowledges the pending use', () => {
  const candle = {
    last_action_seq: 43,
    last_action: {
      kind: 10,
      result: 1,
      item_name: '凤烛',
    },
  };
  assert.equal(itemUseAcknowledged(candle, 41, '凤烛'), true);
});

test('a scripted combat item dismounts before using the ordinary item command', () => {
  // Arrange
  const mounted = { character_state: { mounted: true } };
  const onFoot = { character_state: { mounted: false } };

  // Act
  const mountedPreparation = scriptedCombatItemPreparation(mounted);
  const onFootPreparation = scriptedCombatItemPreparation(onFoot);

  // Assert
  assert.equal(mountedPreparation, 'dismount');
  assert.equal(onFootPreparation, 'use-item');
});

test('dialogue acknowledgement requires closure or a new capability node', () => {
  const before = 'node-a';
  assert.equal(dialogueResponseAcknowledged({
    dialogue: { requires_response: true, node_id: before },
  }, before), false);
  assert.equal(dialogueResponseAcknowledged({
    dialogue: { requires_response: true, node_id: 'node-b' },
  }, before), true);
  assert.equal(dialogueResponseAcknowledged({ dialogue: null }, before), true);
});

test('provider talk retries stop once one server dialogue capability is in flight', () => {
  assert.equal(providerTalkRetryCommand({
    elapsedMs: 10_000, withinSourceRange: false, firstSourceRangeSample: false,
  }), null);
  assert.equal(providerTalkRetryCommand({
    elapsedMs: 30_000, withinSourceRange: false, firstSourceRangeSample: false,
  }), 'talk');
  assert.equal(providerTalkRetryCommand({
    elapsedMs: 40_000, withinSourceRange: true, firstSourceRangeSample: true,
    sourceRangeAgeMs: 0,
  }), 'talknow');
  assert.equal(providerTalkRetryCommand({
    elapsedMs: 50_000, withinSourceRange: true, firstSourceRangeSample: false,
    sourceRangeAgeMs: 10_000,
  }), null);
  assert.equal(providerTalkRetryCommand({
    elapsedMs: 70_000, withinSourceRange: true, firstSourceRangeSample: false,
    sourceRangeAgeMs: 30_000,
  }), null);
});

test('provider talk acknowledgement is correlated to sequence, kind, and target', () => {
  const accepted = {
    last_action_seq: 8,
    last_action: { kind: 3, result: 1, target_id: 'entity/npc/释武尊' },
  };
  assert.equal(providerTalkAcknowledged(accepted, 7, 'entity/npc/释武尊'), true);
  assert.equal(providerTalkAcknowledged(accepted, 8, 'entity/npc/释武尊'), false);
  assert.equal(providerTalkAcknowledged(accepted, 7, 'entity/npc/慧明方丈'), false);
  assert.equal(providerTalkAcknowledged({
    last_action_seq: 8,
    last_action: { kind: 1, result: 1, target_id: 'entity/npc/释武尊' },
  }, 7, 'entity/npc/释武尊'), false);
});
