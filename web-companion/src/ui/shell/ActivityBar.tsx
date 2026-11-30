// Header 活动 shortcuts (the desktop HUD's column beside the minimap): one
// compact row that opens the 活动大使 menu at a page without walking to the
// NPC. Text-only buttons keep the JS bundle budget. The server answers with
// its dialogue, shown by DialogueModal.
import { Button } from '@mantine/core';
import { useDriver } from '../store/driver_context';
import { t } from '../../app/i18n';

/** Server page ids (`WelfareAction::OpenAmbassador`), label, accessible name. */
export const ACTIVITY_SHORTCUTS: ReadonlyArray<{
  readonly page: string;
  readonly label: string;
  readonly name: string;
}> = [
  { page: 'main', label: '活动', name: '活动大使' },
  { page: 'daily', label: '每日', name: '活动大使·今日日常' },
  { page: 'welfare', label: '福利', name: '活动大使·活跃宝箱与签到' },
  { page: 'weekly', label: '周常', name: '活动大使·本周周常' },
  { page: 'tower', label: '副本', name: '活动大使·通天塔' },
  { page: 'calendar', label: '日历', name: '活动大使·活动日历' },
];

export function ActivityBar() {
  const driver = useDriver();
  return (
    <nav className="xl-activity-bar" aria-label={t('活动快捷')}>
      {ACTIVITY_SHORTCUTS.map(({ page, label, name }) => (
        <Button
          key={page}
          size="compact-xs"
          variant="light"
          data-activity={page}
          aria-label={t(name)}
          onClick={() => driver.openAmbassador(page)}
        >
          {t(label)}
        </Button>
      ))}
    </nav>
  );
}
