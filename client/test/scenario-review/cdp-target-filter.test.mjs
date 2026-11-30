import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import test from 'node:test';
import { foreignTargetFromAttachAssertion, installCdpTargetFilter } from './cdp-target-filter.mjs';

function attachAssertion(targetInfo) {
  const error = new Error(`targetInfo: ${JSON.stringify(targetInfo, null, 2)}`);
  error.stack = `Error: ${error.message}\n    at _CRBrowser._onAttachedToTarget (coreBundle.js:1:1)`;
  return error;
}

const serviceWorker = {
  targetId: 'T',
  type: 'service_worker',
  url: 'chrome-extension://abc/thunk.js',
  attached: true,
};

test('an extension service worker without a browser context is recognised as foreign', () => {
  // Arrange
  const error = attachAssertion(serviceWorker);

  // Act
  const foreign = foreignTargetFromAttachAssertion(error);

  // Assert
  assert.equal(foreign?.type, 'service_worker');
});

test('a page target or a target with a browser context is never filtered', () => {
  // Arrange
  const errors = [
    attachAssertion({ ...serviceWorker, type: 'page' }),
    attachAssertion({ ...serviceWorker, browserContextId: 'C' }),
    new Error('targetInfo: not json'),
    new Error('something else'),
  ];

  // Act
  const results = errors.map(foreignTargetFromAttachAssertion);

  // Assert
  assert.deepEqual(results, [null, null, null, null]);
});

test('the filter swallows the foreign attach assertion and keeps other errors fatal', () => {
  // Arrange
  const target = new EventEmitter();
  const exits = [];
  target.exit = (code) => exits.push(code);
  const log = { warn() {}, error() {} };
  installCdpTargetFilter(target, log);

  // Act
  target.emit('uncaughtException', attachAssertion(serviceWorker));
  target.emit('uncaughtException', new Error('real failure'));

  // Assert
  assert.deepEqual(exits, [1]);
});
