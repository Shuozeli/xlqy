import { describe, expect, it } from 'vitest';
import { minimapImagePath, minimapWindow } from '../../src/ui/world/Minimap';

describe('minimap', () => {
  it('reads the minimap image beside the typed map frame', () => {
    // Arrange
    const frame = 'static/maps/67aa247b.fbs';

    // Act
    const image = minimapImagePath(frame);

    // Assert
    expect(image).toBe('/static/maps/67aa247b.jpg');
    expect(minimapImagePath('')).toBe('');
  });

  it('centres the window on the hero and clamps it at the image edges', () => {
    // Arrange: a 1760 px image of a 28160 px map (scale 1/16), a 160 px window.
    const scale = 1760 / 28160;

    // Act
    const middle = minimapWindow(14080, scale, 1760, 160);
    const left = minimapWindow(100, scale, 1760, 160);
    const right = minimapWindow(28100, scale, 1760, 160);

    // Assert
    expect(middle).toBe(880 - 80);
    expect(left).toBe(0);
    expect(right).toBe(1760 - 160);
  });

  it('centres an image narrower than the window', () => {
    // Arrange: a 100 px wide image in a 160 px window.

    // Act
    const narrow = minimapWindow(500, 1 / 16, 100, 160);

    // Assert
    expect(narrow).toBe(-30);
  });
});
