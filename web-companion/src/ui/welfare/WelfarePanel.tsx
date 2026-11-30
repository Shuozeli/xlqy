// 福利 tab: today's 活跃度 (sources and progress), the five chests (领取),
// the month's 签到 calendar with its milestones, the weekly 元宝 cap, the
// 周活跃 chests, the 赛季 track and 成就.
// Every number and rule comes from the server; the 活动大使 NPC in 杭州城
// shows the same data in its dialogue menu.
import { Badge, Button, Card, Group, Loader, Progress, Stack, Text, Title } from '@mantine/core';
import { useEffect } from 'react';
import type { Welfare } from '../../app/play_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

const WEEKDAYS = ['一', '二', '三', '四', '五', '六', '日'];

function percent(value: number, max: number): number {
  return max <= 0 ? 0 : Math.min(100, Math.round((value * 100) / max));
}

function Points({ welfare }: { readonly welfare: Welfare }) {
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between">
        <Title order={4}>{t('今日活跃度')}</Title>
        <Text fw={700} aria-label={t("活跃度")}>
          {welfare.points}/{welfare.pointsCap}
        </Text>
      </Group>
      <Progress value={percent(welfare.points, welfare.pointsCap)} mt="xs" aria-label={t("活跃度进度")} />
      <ul className="xl-welfare-sources" aria-label={t("活跃度来源")}>
        {welfare.sources.map((source) => (
          <li key={source.label}>
            <span>{source.label}</span>
            <span>
              {source.points}/{source.maxPoints}
            </span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Chests({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  return (
    <Card withBorder radius="md" padding="sm">
      <Title order={4}>{t('活跃宝箱')}</Title>
      <Text size="xs" c="dimmed">
        {welfare.accountLine}
      </Text>
      <ul className="xl-welfare-chests" aria-label={t("活跃宝箱")}>
        {welfare.chests.map((chest) => (
          <li key={chest.tier}>
            <div className="xl-row-main">
              <Text fw={600}>{tf('${chest.pointsRequired}点', [chest.pointsRequired])}</Text>
              <Text size="xs" c="dimmed">
                {chest.contents}
              </Text>
            </div>
            {chest.claimed ? (
              <Badge variant="light" color="gray">
                {t('已领取')}
              </Badge>
            ) : (
              <Button
                size="compact-sm"
                disabled={!chest.claimable || welfare.pending}
                onClick={() => driver.welfareClaimChest(chest.tier)}
                aria-label={tf('领取${chest.pointsRequired}点宝箱', [chest.pointsRequired])}
              >
                {t('领取')}
              </Button>
            )}
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Calendar({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  const blanks = Array.from({ length: welfare.firstWeekday }, (_, index) => index);
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between">
        <Title order={4}>{tf('签到 · ${welfare.monthLabel}', [welfare.monthLabel])}</Title>
        <Button
          size="compact-sm"
          disabled={welfare.signedToday || welfare.pending}
          onClick={() => driver.welfareSignIn()}
        >
          {welfare.signedToday ? t('今日已签到') : t('今日签到')}
        </Button>
      </Group>
      <Text size="xs" c="dimmed">
        {tf('本月已签到${welfare.signedCount}天，每日奖励：${welfare.signDailyContents}（不能补签）', [welfare.signedCount, welfare.signDailyContents])}
      </Text>
      <div className="xl-calendar" role="grid" aria-label={t("签到日历")}>
        {WEEKDAYS.map((day) => (
          <span key={`h${day}`} className="xl-calendar-head" role="columnheader">
            {t(day)}
          </span>
        ))}
        {blanks.map((index) => (
          <span key={`b${index}`} aria-hidden />
        ))}
        {welfare.days.map((day) => (
          <span
            key={day.day}
            role="gridcell"
            className="xl-calendar-day"
            data-signed={day.signed || undefined}
            data-today={day.today || undefined}
            aria-label={day.signed ? tf('${day.day}日已签到', [day.day]) : tf('${day.day}日', [day.day])}
          >
            {day.day}
          </span>
        ))}
      </div>
      <ul className="xl-welfare-sources" aria-label={t("累计签到奖励")}>
        {welfare.milestones.map((milestone) => (
          <li key={milestone.days}>
            <span>
              累计{milestone.days}天{milestone.reached ? t('（已达成）') : ''}
            </span>
            <span>{milestone.contents}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Week({ welfare }: { readonly welfare: Welfare }) {
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between">
        <Title order={4}>{t('本周元宝')}</Title>
        <Text fw={700}>
          {welfare.weekItemGold}/{welfare.weekItemGoldCap}
        </Text>
      </Group>
      <Progress value={percent(welfare.weekItemGold, welfare.weekItemGoldCap)} mt="xs" aria-label={t("本周元宝进度")} />
      <Text size="xs" c="dimmed" mt={4}>
        {t('元宝来自80点宝箱和累计签到，每周一清零重新计算上限。')}
      </Text>
      {welfare.expLine !== '' && (
        <Text size="xs" mt={4}>
          {welfare.expLine}
        </Text>
      )}
    </Card>
  );
}

function WeeklyChests({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between">
        <Title order={4}>{t('周活跃')}</Title>
        <Text fw={700} aria-label={t("本周活跃")}>
          {tf('本周活跃 ${welfare.weekPoints}', [welfare.weekPoints])}
        </Text>
      </Group>
      <Text size="xs" c="dimmed">
        {t('每日活跃度累计为周活跃，每周一 00:00 重置')}
      </Text>
      <ul className="xl-welfare-chests" aria-label={t("周活跃宝箱")}>
        {welfare.weeklyChests.map((chest) => (
          <li key={chest.tier}>
            <div className="xl-row-main">
              <Text fw={600}>{tf('${chest.pointsRequired}点', [chest.pointsRequired])}</Text>
              <Text size="xs" c="dimmed">
                {chest.contents}
              </Text>
            </div>
            {chest.claimed ? (
              <Badge variant="light" color="gray">
                {t('已领')}
              </Badge>
            ) : chest.claimable ? (
              <Button
                size="compact-sm"
                disabled={welfare.pending}
                onClick={() => driver.welfareClaimWeekly(chest.tier)}
                aria-label={tf('领取${chest.pointsRequired}点周活跃宝箱', [chest.pointsRequired])}
              >
                {t('领取')}
              </Button>
            ) : (
              <Badge variant="light" color="gray">
                {t('未达到')}
              </Badge>
            )}
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Season({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  const season = welfare.season;
  if (!season.active) {
    return (
      <Card withBorder radius="md" padding="sm">
        <Title order={4}>{t('赛季')}</Title>
        <Text size="sm" c="dimmed">
          {t('当前没有进行中的赛季')}
        </Text>
      </Card>
    );
  }
  return (
    <Card withBorder radius="md" padding="sm">
      <Group justify="space-between">
        <Title order={4}>{tf('赛季 · ${season.name}', [season.name])}</Title>
        {season.anyClaimable && (
          <Button size="compact-sm" disabled={welfare.pending} onClick={() => driver.welfareClaimSeason(0)}>
            {t('全部领取')}
          </Button>
        )}
      </Group>
      <Text size="xs" c="dimmed">
        {tf('${season.dateRange}，赛季结束后未领取的奖励作废', [season.dateRange])}
      </Text>
      <Group justify="space-between" mt="xs">
        <Text size="sm">{tf('赛季积分 ${season.points}', [season.points])}</Text>
        <Text fw={700} aria-label={t("赛季等级")}>
          {season.level}/{season.levelMax}
        </Text>
      </Group>
      {season.nextNeeded > 0 ? (
        <>
          <Progress value={percent(season.nextProgress, season.nextNeeded)} mt="xs" aria-label={t("赛季升级进度")} />
          <Text size="xs" c="dimmed" mt={4}>
            {tf('距下一级 ${season.nextProgress}/${season.nextNeeded}', [season.nextProgress, season.nextNeeded])}
          </Text>
        </>
      ) : (
        <Text size="xs" c="dimmed" mt={4}>
          {t('已达赛季最高等级')}
        </Text>
      )}
      <ul className="xl-welfare-chests" aria-label={t("赛季奖励")}>
        {season.levels.map((level) => (
          <li key={level.level} data-major={level.major || undefined}>
            <div className="xl-row-main">
              <Group gap={6}>
                <Text fw={level.major ? 700 : 600} c={level.major ? 'yellow' : undefined}>
                  {tf('${level.level}级', [level.level])}
                </Text>
                {level.major && (
                  <Badge size="xs" color="yellow" variant="light">
                    {t('大奖')}
                  </Badge>
                )}
              </Group>
              <Text size="xs" c="dimmed">
                {level.contents}
              </Text>
            </div>
            {level.claimed ? (
              <Badge variant="light" color="gray">
                {t('已领')}
              </Badge>
            ) : level.claimable ? (
              <Button
                size="compact-sm"
                disabled={welfare.pending}
                onClick={() => driver.welfareClaimSeason(level.level)}
                aria-label={tf('领取赛季${level.level}级奖励', [level.level])}
              >
                {t('领取')}
              </Button>
            ) : (
              <Badge variant="light" color="gray">
                {t('未达到')}
              </Badge>
            )}
          </li>
        ))}
      </ul>
    </Card>
  );
}

function Achievements({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  const categories = [...new Set(welfare.achievements.map((achievement) => achievement.category))];
  return (
    <Card withBorder radius="md" padding="sm">
      <Title order={4}>{t('成就')}</Title>
      {categories.map((category) => (
        <div key={category}>
          <Text fw={600} size="sm" mt="xs">
            {category}
          </Text>
          <ul className="xl-welfare-chests" aria-label={tf('成就·${category}', [category])}>
            {welfare.achievements
              .filter((achievement) => achievement.category === category)
              .map((achievement) => (
                <li key={achievement.id}>
                  <div className="xl-row-main">
                    <Text fw={600}>
                      {achievement.name}
                      <Text span size="xs" c="dimmed" ml={6}>
                        {achievement.progress}/{achievement.target}
                      </Text>
                    </Text>
                    <Text size="xs" c="dimmed">
                      {achievement.description}
                    </Text>
                    <Text size="xs" c="dimmed">
                      {achievement.contents}
                    </Text>
                  </div>
                  {achievement.claimed ? (
                    <Badge variant="light" color="gray">
                      {t('已领取')}
                    </Badge>
                  ) : achievement.claimable ? (
                    <Button
                      size="compact-sm"
                      disabled={welfare.pending}
                      onClick={() => driver.welfareClaimAchievement(achievement.id)}
                      aria-label={tf('领取成就${achievement.name}', [achievement.name])}
                    >
                      {t('领取')}
                    </Button>
                  ) : (
                    <Badge variant="light" color="blue">
                      {t('进行中')}
                    </Badge>
                  )}
                </li>
              ))}
          </ul>
        </div>
      ))}
    </Card>
  );
}

export function WelfarePanel({ welfare }: { readonly welfare: Welfare }) {
  const driver = useDriver();
  useEffect(() => {
    driver.welfareOpen();
  }, [driver]);
  if (!welfare.loaded) {
    return <Loader size="sm" aria-label={t("正在读取福利")} />;
  }
  return (
    <Stack gap="sm">
      {welfare.message !== '' && (
        <Text size="sm" role="status">
          {welfare.message}
        </Text>
      )}
      <Points welfare={welfare} />
      <Chests welfare={welfare} />
      <Calendar welfare={welfare} />
      <Week welfare={welfare} />
      <WeeklyChests welfare={welfare} />
      <Season welfare={welfare} />
      <Achievements welfare={welfare} />
    </Stack>
  );
}
