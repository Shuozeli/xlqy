// Source chat input limit: the edit box holds 78 GBK bytes and the server
// cuts at 79 (GameServer GameMain.cpp:3402). ASCII costs one byte, every
// other character two, as in client/crates/core/src/source_bytes.rs.
export const CHAT_TEXT_BYTES = 78;

function charBytes(character: string): number {
  return (character.codePointAt(0) ?? 0) < 0x80 ? 1 : 2;
}

/** Longest prefix of `text` that fits in `maximum` GBK bytes. */
export function truncateChatText(text: string, maximum: number = CHAT_TEXT_BYTES): string {
  let used = 0;
  let end = 0;
  for (const character of text) {
    used += charBytes(character);
    if (used > maximum) break;
    end += character.length;
  }
  return text.slice(0, end);
}
