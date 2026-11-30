// @vitest-environment happy-dom
import { screen, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { fakePlay, freeable } from './support/fakes';
import { renderWorld } from './support/world';

function shopWith(rows: ReadonlyArray<{ name: string; max_quantity: number }>) {
  const shop = freeable({
    title: '藏珍阁',
    rows: rows.map((row) => freeable({ price: '2元宝', icon_id: '', available: true, ...row })),
  });
  return { play: fakePlay({ shop }) };
}

function buyButton(name: string) {
  const row = screen.getByText(name).closest('li');
  if (!row) throw new Error(`no shop row ${name}`);
  return within(row).getByRole('button', { name: '购买' });
}

describe('商店 purchase', () => {
  it('buys a single-only item with a confirmation and no quantity input', async () => {
    // Arrange
    const { facade, user } = renderWorld(shopWith([{ name: '灵风', max_quantity: 1 }]));
    await user.click(buyButton('灵风'));
    const dialog = screen.getByRole('dialog', { name: '购买 灵风' });

    // Act
    await user.click(within(dialog).getByRole('button', { name: '购买' }));

    // Assert
    expect(within(dialog).queryByRole('textbox')).toBeNull();
    expect(facade.calls).toContain('buy:0:1');
  });

  it('asks stackable merchandise for a quantity and sends it unchanged', async () => {
    // Arrange
    const { facade, user } = renderWorld(shopWith([{ name: '魔魄', max_quantity: 10000 }]));
    await user.click(buyButton('魔魄'));
    const dialog = screen.getByRole('dialog', { name: '购买 魔魄' });
    const input = within(dialog).getByRole('textbox');

    // Act
    await user.clear(input);
    await user.type(input, '10000');
    await user.click(within(dialog).getByRole('button', { name: '购买' }));

    // Assert
    expect(facade.calls).toContain('buy:0:10000');
  });
});
