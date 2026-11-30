// In-world layout: sticky status bar (+ navigation progress, trade banner),
// one tab panel, bottom tabs / sidebar, and the pop-ups (对话, 邀请, 商店).
import { Button, Group, Paper, Text } from '@mantine/core';
import { useEffect, useRef, useState } from 'react';
import type { Play } from '../../app/play_model';
import type { Sheet } from '../../app/view_model';
import { AssistantPanel } from '../assistant/AssistantPanel';
import { CharacterPanel } from '../character/CharacterPanel';
import { ChatPanel } from '../chat/ChatPanel';
import { BagPanel } from '../items/BagPanel';
import { ShopModal } from '../items/ShopModal';
import { NavigationPanel } from '../navigation/NavigationPanel';
import { DialogueModal } from '../overlays/DialogueModal';
import { LogPanel } from '../log/LogPanel';
import { TasksPanel } from '../tasks/TasksPanel';
import { WelfarePanel } from '../welfare/WelfarePanel';
import { InvitePrompt, pendingInvites } from '../overlays/InvitePrompt';
import { SocialPanel } from '../social/SocialPanel';
import { NavProgress } from './NavProgress';
import { ActivityBar } from './ActivityBar';
import { StatusBar } from './StatusBar';
import { TabNav, TABS } from './TabNav';
import { useUi, type TabId } from './ui_state';
import { t, tf } from '../../app/i18n';

function TradeBanner({ play }: { readonly play: Play }) {
  const ui = useUi();
  const trade = play.social.trade;
  if (!trade.active || (ui.tab === 'social' && ui.socialSection === 'trade')) return null;
  return (
    <Paper withBorder p="xs" mt="xs" radius="md">
      <Group justify="space-between" wrap="nowrap">
        <Text size="sm">{tf('正在与 ${trade.partner} 交易', [trade.partner])}</Text>
        <Button
          size="xs"
          onClick={() => {
            ui.setSocialSection('trade');
            ui.setTab('social');
          }}
        >
          {t('查看交易')}
        </Button>
      </Group>
    </Paper>
  );
}

/** Chat lines arrived while the 聊天 tab was not open. */
function useUnseenChat(lines: readonly string[], open: boolean): boolean {
  const [seen, setSeen] = useState(lines.length === 0 ? '' : lines[lines.length - 1]);
  const last = lines.length === 0 ? '' : lines[lines.length - 1];
  useEffect(() => {
    if (open) setSeen(last);
  }, [open, last]);
  return !open && last !== seen;
}

/** Follow the game: an opened 仓库 shows 背包, a started 交易 shows 社交 · 交易. */
function useFollowPanels(play: Play | null) {
  const ui = useUi();
  const warehouse = play?.warehouseOpen ?? false;
  const trading = play?.social.trade.active ?? false;
  const before = useRef({ warehouse, trading });
  useEffect(() => {
    if (warehouse && !before.current.warehouse) ui.setTab('bag');
    if (trading && !before.current.trading) {
      ui.setSocialSection('trade');
      ui.setTab('social');
    }
    before.current = { warehouse, trading };
  }, [warehouse, trading, ui]);
}

function Panel({ tab, sheet, play }: { readonly tab: TabId; readonly sheet: Sheet; readonly play: Play | null }) {
  if (tab === 'character') return <CharacterPanel sheet={sheet} />;
  if (tab === 'bag') return <BagPanel sheet={sheet} play={play} />;
  if (!play) return <Text c="dimmed">{t('正在读取世界数据……')}</Text>;
  if (tab === 'nav') return <NavigationPanel nav={play.navigation} />;
  if (tab === 'social') return <SocialPanel sheet={sheet} play={play} />;
  if (tab === 'assistant') return <AssistantPanel assistant={play.assistant} afk={play.afk} />;
  if (tab === 'log') return <LogPanel log={play.log} />;
  if (tab === 'tasks') return <TasksPanel tasks={play.tasks} />;
  if (tab === 'welfare') return <WelfarePanel welfare={play.welfare} />;
  return <ChatPanel lines={play.chat} />;
}

export function WorldShell({ sheet, play }: { readonly sheet: Sheet; readonly play: Play | null }) {
  const ui = useUi();
  const dialogue = play?.dialogue ?? null;
  useFollowPanels(play);
  const unseenChat = useUnseenChat(play?.chat ?? [], ui.tab === 'chat');
  const badges = new Set<TabId>();
  if (play && (pendingInvites(play.social).length > 0 || play.social.trade.active)) badges.add('social');
  if (unseenChat) badges.add('chat');
  if (play?.assistant.config.dirty) badges.add('assistant');
  const title = t(TABS.find((entry) => entry.id === ui.tab)?.label ?? '');
  return (
    <div className="xl-shell">
      <header className="xl-header">
        <div className="xl-header-inner">
          <StatusBar sheet={sheet} play={play} />
          {play && <ActivityBar />}
          {play && <NavProgress nav={play.navigation} />}
          {play && <TradeBanner play={play} />}
        </div>
      </header>
      <TabNav variant="side" badges={badges} />
      <main className="xl-main" aria-label={title}>
        <div className="xl-main-inner">
          <Panel tab={ui.tab} sheet={sheet} play={play} />
        </div>
      </main>
      <TabNav variant="bar" badges={badges} />
      {dialogue && <DialogueModal dialogue={dialogue} />}
      {play?.shop && <ShopModal shop={play.shop} bag={sheet.bag} />}
      {play && !dialogue && <InvitePrompt social={play.social} />}
    </div>
  );
}
