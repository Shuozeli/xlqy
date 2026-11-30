import test from 'node:test';
import assert from 'node:assert/strict';
import {
  activityProfileMatches,
  activityToggleIndexes,
  assertSourceSkillSlots,
} from './contract.mjs';

function fixture() {
  return {
    saved_attack_skills: Array.from({ length: 6 }, (_, index) => ({
      quick_slot: index, skill_id: '', min_interval_ms: (index + 1) * 1000, disabled: false,
    })),
    saved_support_skills: Array.from({ length: 4 }, (_, index) => ({
      quick_slot: index + 6,
      skill_id: '',
      min_interval_ms: index === 3 ? 40_000 : (index + 1) * 100_000,
      disabled: false,
    })),
  };
}

test('the complete six-plus-four source fixture is accepted', () => {
  // Arrange
  const config = fixture();
  // Act / Assert
  assert.doesNotThrow(() => assertSourceSkillSlots(config));
});

test('the activity plan disables only mining when source defaults are all enabled', () => {
  // Arrange
  const activities = ['combat', 'pickup', 'gather', 'mine', 'skin']
    .map((kind) => ({ kind, enabled: true }));

  // Act
  const toggles = activityToggleIndexes(activities, ['pickup', 'skin', 'gather', 'combat']);

  // Assert
  assert.deepEqual(toggles, [3]);
});

test('the activity plan enables the requested matrix from an all-disabled profile', () => {
  // Arrange
  const activities = ['combat', 'pickup', 'gather', 'mine', 'skin']
    .map((kind) => ({ kind, enabled: false }));

  // Act
  const toggles = activityToggleIndexes(activities, ['pickup', 'skin', 'gather', 'combat']);

  // Assert
  assert.deepEqual(toggles, [0, 1, 2, 4]);
});

test('the enabled activity profile ignores transport order', () => {
  // Arrange
  const activities = ['combat', 'pickup', 'gather', 'mine', 'skin']
    .map((kind) => ({ kind, enabled: kind !== 'mine' }));

  // Act
  const matches = activityProfileMatches(activities, ['pickup', 'skin', 'gather', 'combat']);

  // Assert
  assert.equal(matches, true);
});

test('the enabled activity profile rejects an extra enabled activity', () => {
  // Arrange
  const activities = ['combat', 'pickup', 'gather', 'mine', 'skin']
    .map((kind) => ({ kind, enabled: true }));

  // Act
  const matches = activityProfileMatches(activities, ['pickup', 'skin', 'gather', 'combat']);

  // Assert
  assert.equal(matches, false);
});

for (const group of ['attack', 'support']) {
  for (let index = 0; index < (group === 'attack' ? 6 : 4); index += 1) {
    for (const field of ['quick_slot', 'skill_id', 'min_interval_ms', 'disabled']) {
      test(`${group} slot ${index + 1} rejects changed ${field}`, () => {
        // Arrange
        const config = fixture();
        const slot = config[`saved_${group}_skills`][index];
        slot[field] = field === 'skill_id' ? 'legacy-skill-id'
          : field === 'disabled' ? !slot[field] : slot[field] + 1;
        // Act / Assert
        assert.throws(() => assertSourceSkillSlots(config), new RegExp(`${group} slot ${index + 1}:`));
      });
    }
  }
  test(`${group} detects swapped source quick-slot rows`, () => {
    // Arrange
    const config = fixture();
    const slots = config[`saved_${group}_skills`];
    [slots[0], slots[1]] = [slots[1], slots[0]];
    // Act / Assert
    assert.throws(() => assertSourceSkillSlots(config));
  });
  for (const invalid of [undefined, null, {}, [], 'six', Array(10)]) {
    test(`${group} fails closed for malformed or wrong-sized recovered slots: ${String(invalid)}`, () => {
      // Arrange
      const config = fixture();
      config[`saved_${group}_skills`] = invalid;
      // Act / Assert
      assert.throws(() => assertSourceSkillSlots(config), /expected .* recovered slots/);
    });
  }
}
