import assert from 'node:assert/strict';
import test from 'node:test';
import {
  assertAncientBeastTeamReward,
  assertTwoMemberParty,
  bagQuantity,
  snapshotMultiplayerReward,
} from './multiplayer-reward.mjs';

function render({ name, level = 1, ascension = 0, experience = 0, numen = 0, fame = 0,
  bag = [], chat = [] } = {}) {
  return {
    character_state: { name, level, asc_class: ascension, exp: experience, numen, fame },
    inventory_state: { bag },
    chat: chat.map((text) => ({ text })),
  };
}

test('multiplayer reward snapshot aggregates stacks and preserves team identity', () => {
  // Arrange
  const value = render({ name: '试炼队长', bag: [
    { name: '试炼石', quantity: 2 },
    { name: '试炼石', quantity: 3 },
  ] });
  value.window = { team: { members: [
    { name: '试炼队长', is_leader: true },
    { name: '试炼队友', is_leader: false },
  ] } };

  // Act
  const snapshot = snapshotMultiplayerReward(value);

  // Assert
  assert.equal(bagQuantity(value, '试炼石'), 5);
  assert.deepEqual(snapshot.team, [
    { name: '试炼队长', isLeader: true },
    { name: '试炼队友', isLeader: false },
  ]);
  assert.doesNotThrow(() => assertTwoMemberParty(value, '试炼队长', '试炼队友'));
});

test('ancient beast team reward distinguishes killer bundle from teammate EXP', () => {
  // Arrange
  const message = '恭喜『试炼队长』打败远古神兽，获得100万经验奖励。他的队友获得20万经验。';
  const leaderBefore = snapshotMultiplayerReward(render({ name: '试炼队长' }));
  const memberBefore = snapshotMultiplayerReward(render({ name: '试炼队友' }));
  const leaderAfter = snapshotMultiplayerReward(render({
    name: '试炼队长', experience: 1_000_000, numen: 50, fame: 10,
    bag: [{ name: '试炼石', quantity: 1 }, { name: '土宝箱钥匙', quantity: 1 }],
    chat: [message],
  }));
  const memberAfter = snapshotMultiplayerReward(render({
    name: '试炼队友', experience: 200_000, chat: [message],
  }));

  // Act
  const outcome = assertAncientBeastTeamReward({
    leaderBefore, leaderAfter, memberBefore, memberAfter,
  });

  // Assert
  assert.deepEqual(outcome.leaderDelta, {
    experience: 1_000_000, numen: 50, fame: 10, trialStones: 1, earthKeys: 1,
  });
  assert.deepEqual(outcome.memberDelta, {
    experience: 200_000, numen: 0, fame: 0, trialStones: 0, earthKeys: 0,
  });
});

test('ancient beast team reward preserves source EXP cap for third-ascension level 90', () => {
  // Arrange
  const message = '恭喜『试炼队长』打败远古神兽，获得100万经验奖励。他的队友获得20万经验。';
  const leaderBefore = snapshotMultiplayerReward(render({
    name: '试炼队长', level: 90, ascension: 3,
  }));
  const memberBefore = snapshotMultiplayerReward(render({
    name: '试炼队友', level: 90, ascension: 3,
  }));
  const leaderAfter = snapshotMultiplayerReward(render({
    name: '试炼队长', level: 90, ascension: 3, numen: 51, fame: 10,
    bag: [{ name: '试炼石', quantity: 1 }, { name: '土宝箱钥匙', quantity: 1 }],
    chat: [message],
  }));
  const memberAfter = snapshotMultiplayerReward(render({
    name: '试炼队友', level: 90, ascension: 3, chat: [message],
  }));

  // Act
  const outcome = assertAncientBeastTeamReward({
    leaderBefore, leaderAfter, memberBefore, memberAfter,
  });

  // Assert
  assert.equal(outcome.leaderExperienceCapped, true);
  assert.equal(outcome.memberExperienceCapped, true);
  assert.equal(outcome.leaderDelta.experience, 0);
  assert.equal(outcome.memberDelta.experience, 0);
  assert.equal(outcome.leaderDelta.numen, 51);
});
