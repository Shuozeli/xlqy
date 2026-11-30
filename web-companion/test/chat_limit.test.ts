import { describe, expect, it } from 'vitest';
import { CHAT_TEXT_BYTES, truncateChatText } from '../src/ui/chat/chat_limit';

describe('chat text limit', () => {
  it('cuts hanzi at the 78-byte source limit', () => {
    // Arrange
    const text = '好'.repeat(40);

    // Act
    const cut = truncateChatText(text);

    // Assert
    expect(cut).toBe('好'.repeat(39));
  });

  it('counts ASCII as one byte and keeps short text unchanged', () => {
    // Arrange
    const text = 'a'.repeat(CHAT_TEXT_BYTES + 5);

    // Act
    const results = [truncateChatText(text), truncateChatText('你好 hi')];

    // Assert
    expect(results).toEqual(['a'.repeat(CHAT_TEXT_BYTES), '你好 hi']);
  });
});
