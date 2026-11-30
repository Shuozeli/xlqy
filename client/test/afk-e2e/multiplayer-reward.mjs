function finite(value) {
  return Number.isFinite(value) ? value : 0;
}

export function bagQuantity(render, name) {
  return render.inventory_state?.bag
    ?.filter((item) => item.name === name)
    .reduce((sum, item) => sum + finite(item.quantity), 0) ?? 0;
}

export function snapshotMultiplayerReward(render) {
  return {
    name: render.character_state?.name ?? '',
    level: finite(render.character_state?.level),
    ascension: finite(render.character_state?.asc_class),
    experience: finite(render.character_state?.exp),
    numen: finite(render.character_state?.numen),
    fame: finite(render.character_state?.fame),
    trialStones: bagQuantity(render, '试炼石'),
    earthKeys: bagQuantity(render, '土宝箱钥匙'),
    team: (render.window?.team?.members ?? []).map((member) => ({
      name: member.name,
      isLeader: member.is_leader === true,
    })),
    chat: (render.chat ?? []).map((line) => line.text ?? ''),
  };
}

export function assertTwoMemberParty(render, leader, member) {
  const roster = render.window?.team?.members ?? [];
  if (roster.length !== 2) throw new Error(`expected two team members: ${JSON.stringify(roster)}`);
  if (!roster.some((entry) => entry.name === leader && entry.is_leader === true)) {
    throw new Error(`missing authoritative leader ${leader}: ${JSON.stringify(roster)}`);
  }
  if (!roster.some((entry) => entry.name === member && entry.is_leader !== true)) {
    throw new Error(`missing authoritative member ${member}: ${JSON.stringify(roster)}`);
  }
}

export function assertAncientBeastTeamReward({
  leaderBefore,
  leaderAfter,
  memberBefore,
  memberAfter,
}) {
  const leaderDelta = {
    experience: leaderAfter.experience - leaderBefore.experience,
    numen: leaderAfter.numen - leaderBefore.numen,
    fame: leaderAfter.fame - leaderBefore.fame,
    trialStones: leaderAfter.trialStones - leaderBefore.trialStones,
    earthKeys: leaderAfter.earthKeys - leaderBefore.earthKeys,
  };
  const memberDelta = {
    experience: memberAfter.experience - memberBefore.experience,
    numen: memberAfter.numen - memberBefore.numen,
    fame: memberAfter.fame - memberBefore.fame,
    trialStones: memberAfter.trialStones - memberBefore.trialStones,
    earthKeys: memberAfter.earthKeys - memberBefore.earthKeys,
  };
  const leaderExperienceCapped = leaderBefore.ascension === 3 && leaderBefore.level >= 90;
  const memberExperienceCapped = memberBefore.ascension === 3 && memberBefore.level >= 90;
  if ((!leaderExperienceCapped && leaderDelta.experience < 1_000_000)
      || (leaderExperienceCapped && leaderDelta.experience !== 0)) {
    throw new Error(`leader did not receive source team-kill EXP: ${JSON.stringify(leaderDelta)}`);
  }
  if ((!memberExperienceCapped && memberDelta.experience < 200_000)
      || (memberExperienceCapped && memberDelta.experience !== 0)) {
    throw new Error(`member did not receive source AddExpToTeam reward: ${JSON.stringify(memberDelta)}`);
  }
  if (leaderDelta.numen < 50 || leaderDelta.fame !== 10
      || leaderDelta.trialStones !== 1 || leaderDelta.earthKeys !== 1) {
    throw new Error(`leader source reward bundle mismatch: ${JSON.stringify(leaderDelta)}`);
  }
  if (memberDelta.numen !== 0 || memberDelta.fame !== 0
      || memberDelta.trialStones !== 0 || memberDelta.earthKeys !== 0) {
    throw new Error(`member incorrectly received killer-only rewards: ${JSON.stringify(memberDelta)}`);
  }
  const worldMessage = '打败远古神兽，获得100万经验奖励。他的队友获得20万经验';
  if (!leaderAfter.chat.some((line) => line.includes(worldMessage))
      || !memberAfter.chat.some((line) => line.includes(worldMessage))) {
    throw new Error('team-kill world message did not reach both browser sockets');
  }
  return {
    leaderDelta,
    memberDelta,
    leaderExperienceCapped,
    memberExperienceCapped,
    worldMessage,
  };
}
