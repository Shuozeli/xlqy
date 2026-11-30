import { describe, expect, it } from 'vitest';
import { itemIconUrl, placeholderGlyph } from '../src/ui/icon/ItemIcon';

describe('item icons', () => {
  it('builds immutable icon URLs only from content ids', () => {
    // Arrange
    const ids = ['0123456789abcdef', '../../etc/passwd', null];

    // Act
    const urls = ids.map(itemIconUrl);

    // Assert
    expect(urls).toEqual(['/icons/i/0123456789abcdef.png', null, null]);
  });

  it('uses the first character of the name as the placeholder', () => {
    // Arrange
    const names = ['玄铁剑', '  ', '𠀀字'];

    // Act
    const glyphs = names.map(placeholderGlyph);

    // Assert
    expect(glyphs).toEqual(['玄', '？', '𠀀']);
  });
});
