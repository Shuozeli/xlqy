import assert from 'node:assert/strict';
import test from 'node:test';

import {
  BAG_SLOT_COUNT,
  CRAFT_SLOT_COUNT,
  completedCraftFailure,
  containerItemQuantity,
  craftWorkflowItemQuantity,
  findContainerItemSlot,
  firstEmptyContainerSlot,
} from './craft-control.mjs';

test('craft workflow inventory counts bag, life-skill container, and cursor', () => {
  const render = {
    inventory_state: {
      bag: [{ index: 11, name: '香樟树叶', quantity: 4 }],
      craft: [{ index: 0, name: '香樟树叶', quantity: 6 }],
      cursor: { index: 0, name: '香樟树叶', quantity: 2 },
    },
  };
  assert.equal(containerItemQuantity(render, 'craft', '香樟树叶'), 6);
  assert.equal(craftWorkflowItemQuantity(render, '香樟树叶'), 12);
  assert.deepEqual(findContainerItemSlot(render, 'bag', '香樟树叶'), {
    index: 11,
    name: '香樟树叶',
    quantity: 4,
  });
});

test('craft workflow selects stable empty source-shaped slots', () => {
  const render = {
    inventory_state: {
      bag: [{ index: 0 }, { index: 2 }],
      craft: [{ index: 0 }, { index: 1 }],
    },
  };
  assert.equal(firstEmptyContainerSlot(render, 'bag', BAG_SLOT_COUNT), 1);
  assert.equal(firstEmptyContainerSlot(render, 'craft', CRAFT_SLOT_COUNT), 2);
});

test('only the matching completed failed craft is terminal rejection evidence', () => {
  const failed = {
    window: {
      life_skill: {
        phase: 'completed',
        result: { ok: false, action: 9, recipe: '香皂', reason: 'missing-materials' },
      },
    },
  };
  assert.equal(completedCraftFailure(failed, 9, '香皂')?.reason, 'missing-materials');
  assert.equal(completedCraftFailure(failed, 8, '香皂'), null);
});
