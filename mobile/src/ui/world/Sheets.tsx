import { useState } from 'preact/hooks';
import type { DialogueView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { Markup } from './markup';

export function Sheet({ title, onClose, children, name }: { title: string; onClose: () => void; children: preact.ComponentChildren; name: string }) {
  return (
    <section class="sheet" data-sheet={name}>
      <header>
        <b>{title}</b>
        <button class="close" data-action="close-sheet" aria-label="关闭" onClick={onClose}>✕</button>
      </header>
      {children}
    </section>
  );
}

export function DialogueSheet({ driver, dialogue }: { driver: GameDriver; dialogue: DialogueView }) {
  const [reply, setReply] = useState('');
  const replying = dialogue.awaiting_reply;
  return (
    <section class="sheet dialogue" data-sheet="dialogue">
      <header>
        <b>{dialogue.speaker}</b>
        <button class="close" data-action="close-dialogue" aria-label="结束对话" onClick={() => driver.act((f) => f.dialogue_close())}>✕</button>
      </header>
      <p class="dialogue-text"><Markup text={dialogue.text} /></p>
      {replying && dialogue.choices.map((choice, index) => (
        <button key={index} class="choice" data-choice={index} onClick={() => driver.act((f) => f.dialogue_say(index))}>
          <Markup text={choice} />
        </button>
      ))}
      {replying && dialogue.wants_input && (
        <div class="chat-input" style={{ position: 'static', marginTop: '10px' }}>
          <input name="dialogue-input" value={reply} onInput={(e) => setReply(e.currentTarget.value)} />
          <button class="primary" data-action="dialogue-input" onClick={() => { driver.act((f) => f.dialogue_input(reply)); setReply(''); }}>确定</button>
        </div>
      )}
      {/* Pinned to the sheet's bottom (touch.css): a long choice table scrolls
          under it, so 取消 and 结束对话 stay on screen (found by the device E2E). */}
      <div class="choices sheet-actions" data-dialogue-actions style={{ justifyContent: 'flex-end' }}>
        {replying && dialogue.choices.length === 0 && !dialogue.wants_input && (
          <button class="chip on" data-action="dialogue-continue" onClick={() => driver.act((f) => f.dialogue_say(0))}>继续</button>
        )}
        {replying && dialogue.can_cancel && (
          <button class="chip" data-action="dialogue-cancel" onClick={() => driver.act((f) => f.dialogue_cancel())}>取消</button>
        )}
        <button class="chip" data-action="dialogue-end" onClick={() => driver.act((f) => f.dialogue_close())}>结束对话</button>
      </div>
    </section>
  );
}
