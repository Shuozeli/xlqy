import assert from 'node:assert/strict';
import test from 'node:test';

import { bodyPoint } from './resource-aim.mjs';

test('the click goes to the middle of what is drawn, not to a fixed height', () => {
  // Arrange: a herb 20 px high at the feet, 64 px to the right of the player.
  const herb = {
    screen_x: 64, screen_y: 0, world_x: 1942, world_y: 892,
    pick_frame: { min: [1930, 872], max: [1950, 892] },
  };

  // Act
  const point = bodyPoint(herb);

  // Assert
  assert.deepEqual(point, { x: 462, y: 290 });
});
