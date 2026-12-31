import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';

// Godot draws a picture that was freed as a white square. What a script draws
// itself has to be held in a member or a dictionary, never only in a local
// variable of `_draw` (docs/mobile-redesign.md §32).

const SCRIPTS = path.resolve(import.meta.dirname, '../../godot/scripts');
const scripts = readdirSync(SCRIPTS)
  .filter((name) => name.endsWith('.gd'))
  .map((name) => ({ name, text: readFileSync(path.join(SCRIPTS, name), 'utf8') }));

/** Lines of `text` that ask for a picture and keep it in a local variable alone. */
const heldByNobody = (text: string): string[] =>
  text.includes('draw_texture') ? (text.match(/^\s+var \w+.*\b(get_texture|BakedFace\.find)\([^)].*$/gm) ?? []) : [];

describe('Pictures that a phone script draws', () => {
  it('finds the mistake', () => {
    // Arrange
    const script = 'func _draw() -> void:\n\tvar tex: Texture2D = bridge.get_texture(uri)\n\tdraw_texture_rect(tex, all, false)\n';

    // Act
    const found = heldByNobody(script);

    // Assert
    expect(found).toHaveLength(1);
  });

  it('are held as long as they are drawn', () => {
    // Act
    const found = scripts.flatMap(({ name, text }) => heldByNobody(text).map((line) => `${name}: ${line.trim()}`));

    // Assert
    expect(found).toEqual([]);
  });

  it('have no name that counts on', () => {
    // Act: an instance id is new each time the same picture is read again.
    const found = scripts.filter(({ text }) => text.includes('get_instance_id')).map(({ name }) => name);

    // Assert
    expect(found).toEqual([]);
  });
});
