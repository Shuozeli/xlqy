// Page-only UI state (which tab is open, chat draft target). Not game state.
import { createContext, useContext, useMemo, useState, type ReactNode } from 'react';

export type TabId = 'character' | 'bag' | 'nav' | 'tasks' | 'social' | 'assistant' | 'chat' | 'log' | 'welfare';
export type SocialSection = 'friends' | 'team' | 'guild' | 'trade' | 'nearby';

export interface UiState {
  readonly tab: TabId;
  setTab(tab: TabId): void;
  readonly socialSection: SocialSection;
  setSocialSection(section: SocialSection): void;
  /** 私聊 target picked from a friend/player row ('' = none). */
  readonly whisperTo: string;
  /** Open 聊天 with 私聊 to `name`. */
  whisper(name: string): void;
}

const UiContext = createContext<UiState | null>(null);

export function useUi(): UiState {
  const state = useContext(UiContext);
  if (!state) throw new Error('useUi outside UiProvider');
  return state;
}

export function UiProvider({ children, initialTab = 'character' }: { readonly children: ReactNode; readonly initialTab?: TabId }) {
  const [tab, setTab] = useState<TabId>(initialTab);
  const [socialSection, setSocialSection] = useState<SocialSection>('friends');
  const [whisperTo, setWhisperTo] = useState('');
  const value = useMemo<UiState>(
    () => ({
      tab,
      setTab,
      socialSection,
      setSocialSection,
      whisperTo,
      whisper: (name: string) => {
        setWhisperTo(name);
        setTab('chat');
      },
    }),
    [tab, socialSection, whisperTo],
  );
  return <UiContext value={value}>{children}</UiContext>;
}
