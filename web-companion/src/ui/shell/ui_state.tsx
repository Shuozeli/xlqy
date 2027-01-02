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
  readonly draft: { text: string; channel: number; to: string };
  editDraft(change: Partial<UiState['draft']>): void;
  /** Open 聊天 with 私聊 to `name`. */
  whisper(name: string): void;
}

const UiContext = createContext<UiState | null>(null);

export function useUi(): UiState {
  const state = useContext(UiContext);
  if (!state) throw new Error('useUi outside UiProvider');
  return state;
}

// Never carry unsent private text into the world channel or a different conversation.
function key(channel: number, to: string) {
  return channel === 5 ? 'private:' + to.trim() : String(channel);
}

export function UiProvider({ children, initialTab = 'character' }: { readonly children: ReactNode; readonly initialTab?: TabId }) {
  const [tab, setTab] = useState<TabId>(initialTab);
  const [socialSection, setSocialSection] = useState<SocialSection>('friends');
  const [chat, setChat] = useState({ channel: 2, to: '', texts: new Map<string, string>() });
  const { channel, to, texts } = chat;
  const value = useMemo<UiState>(
    () => ({
      tab,
      setTab,
      socialSection,
      setSocialSection,
      draft: { channel, to, text: texts.get(key(channel, to)) ?? '' },
      editDraft: (change) => setChat((prev) => {
        const channel = change.channel ?? prev.channel;
        const to = change.to ?? prev.to;
        if (change.text === undefined) return { ...prev, channel, to };
        const texts = new Map(prev.texts);
        const target = key(channel, to);
        if (change.text) texts.set(target, change.text);
        else texts.delete(target);
        return { channel, to, texts };
      }),
      whisper: (name: string) => {
        setChat((prev) => ({...prev, channel: 5, to: name}));
        setTab('chat');
      },
    }),
    [tab, socialSection, channel, to, texts],
  );
  return <UiContext value={value}>{children}</UiContext>;
}
