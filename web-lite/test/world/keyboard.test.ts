import { expect, it, vi } from 'vitest';
import { heldVector, keyCommand, listenKeys } from '../../src/world/keyboard';

it('opposite arrow keys cancel and diagonals are unit length', () => {
  // Arrange
  const both = new Set(['ArrowLeft', 'ArrowRight']);
  const diagonal = new Set(['ArrowUp', 'ArrowRight']);
  // Act
  const none = heldVector(both);
  const run = heldVector(diagonal)!;
  // Assert
  expect(none).toBeNull();
  expect(Math.hypot(run[0], run[1])).toBeCloseTo(1);
  expect(run[0]).toBeGreaterThan(0);
  expect(run[1]).toBeLessThan(0);
});

it('maps F10 and digits to slots, and ignores F11/F12', () => {
  // Act
  const commands = ['F10', 'Digit5', 'F11', 'F12'].map((c) => keyCommand(c));
  // Assert
  expect(commands).toEqual([{ kind: 'skill', slot: 9 }, { kind: 'item', slot: 4 }, undefined, undefined]);
});

it('matches PC client shortcuts (hotkeys.rs) including WASD window keys, Ctrl+K, and Alt+1..6', () => {
  expect([
    keyCommand('KeyA'),
    keyCommand('KeyE'),
    keyCommand('KeyS'),
    keyCommand('KeyT'),
    keyCommand('KeyY'),
    keyCommand('KeyF'),
    keyCommand('KeyD'),
    keyCommand('KeyP'),
    keyCommand('KeyW'),
    keyCommand('KeyB'),
    keyCommand('KeyL'),
    keyCommand('KeyJ'),
    keyCommand('KeyM'),
    keyCommand('KeyK'),
    keyCommand('KeyK', { ctrlKey: true }),
    keyCommand('KeyQ'),
    keyCommand('KeyZ'),
    keyCommand('KeyG'),
    keyCommand('Space'),
    keyCommand('Digit1', { altKey: true }),
    keyCommand('Digit6', { altKey: true }),
  ]).toEqual([
    { kind: 'menu', key: 'character' },
    { kind: 'menu', key: 'bag' },
    { kind: 'menu', key: 'skills' },
    { kind: 'menu', key: 'tasks', tab: 'log' },
    { kind: 'menu', key: 'tasks', tab: 'offers' },
    { kind: 'menu', key: 'social', tab: 'friends' },
    { kind: 'menu', key: 'social', tab: 'team' },
    { kind: 'menu', key: 'social', tab: 'guild' },
    { kind: 'menu', key: 'social', tab: 'nearby' },
    { kind: 'menu', key: 'vending' },
    { kind: 'menu', key: 'workshop' },
    { kind: 'menu', key: 'log' },
    { kind: 'menu', key: 'map', tab: 'overview' },
    { kind: 'menu', key: 'afk' },
    { kind: 'toggle-afk' },
    { kind: 'mount' },
    { kind: 'sit' },
    { kind: 'cash-shop' },
    { kind: 'pickup' },
    { kind: 'chat-channel', channel: 0 },
    { kind: 'chat-channel', channel: 5 },
  ]);
});

it('typing in a field does not move the hero or trigger shortcuts', () => {
  // Arrange
  const onVector = vi.fn();
  const onCommand = vi.fn();
  const stop = listenKeys(onVector, onCommand);
  const input = document.body.appendChild(document.createElement('input'));
  // Act
  input.dispatchEvent(new KeyboardEvent('keydown', { code: 'ArrowUp', bubbles: true }));
  input.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyE', bubbles: true }));
  // Assert
  expect(onVector).not.toHaveBeenCalled();
  expect(onCommand).not.toHaveBeenCalled();
  stop();
});

it('losing the window releases held arrow keys', () => {
  // Arrange
  const onVector = vi.fn();
  const stop = listenKeys(onVector, vi.fn());
  window.dispatchEvent(new KeyboardEvent('keydown', { code: 'ArrowRight' }));
  // Act
  window.dispatchEvent(new Event('blur'));
  // Assert
  expect(onVector).toHaveBeenLastCalledWith(null);
  stop();
});
