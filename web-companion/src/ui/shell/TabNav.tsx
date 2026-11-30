// Bottom tab bar (phones) and sidebar (≥ 48em): the same nine destinations.
// Labels are Chinese keys, translated at display.
import { UnstyledButton } from '@mantine/core';
import { IconBackpack, IconGift, IconListCheck, IconMessageCircle, IconNotes, IconRobot, IconRoute, IconUser, IconUsers } from '@tabler/icons-react';
import type { ComponentType } from 'react';
import { useUi, type TabId } from './ui_state';
import { t } from '../../app/i18n';

export const TABS: ReadonlyArray<{ readonly id: TabId; readonly label: string; readonly icon: ComponentType<{ size?: number }> }> = [
  { id: 'character', label: '人物', icon: IconUser },
  { id: 'bag', label: '背包', icon: IconBackpack },
  { id: 'nav', label: '导航', icon: IconRoute },
  { id: 'tasks', label: '任务', icon: IconListCheck },
  { id: 'social', label: '社交', icon: IconUsers },
  { id: 'assistant', label: '助手', icon: IconRobot },
  { id: 'chat', label: '聊天', icon: IconMessageCircle },
  { id: 'log', label: '日志', icon: IconNotes },
  { id: 'welfare', label: '福利', icon: IconGift },
];

export function TabNav({ variant, badges }: { readonly variant: 'bar' | 'side'; readonly badges: ReadonlySet<TabId> }) {
  const ui = useUi();
  return (
    <nav className={variant === 'bar' ? 'xl-tabbar' : 'xl-sidebar'} aria-label={variant === 'bar' ? t('底部导航') : t('侧边导航')}>
      {TABS.map(({ id, label, icon: Icon }) => (
        <UnstyledButton
          key={id}
          className="xl-tab"
          data-tab={id}
          data-active={ui.tab === id || undefined}
          aria-current={ui.tab === id ? 'page' : undefined}
          onClick={() => ui.setTab(id)}
        >
          <Icon size={22} />
          <span>{t(label)}</span>
          {badges.has(id) && <span className="xl-tab-dot" aria-label={t("有新内容")} />}
        </UnstyledButton>
      ))}
    </nav>
  );
}
