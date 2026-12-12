"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { holdGameSocket, socketFilter } = require("./socket_gate");

/** A stand-in for `session.webRequest` that records the one listener. */
function fakeWebRequest() {
  const fake = { filter: null, listener: null };
  fake.onBeforeRequest = (filter, listener) => {
    fake.filter = filter;
    fake.listener = listener;
  };
  fake.request = () => new Promise((resolve) => fake.listener({ url: "ws://127.0.0.1:4100/ws" }, resolve));
  return fake;
}

const tick = () => new Promise((resolve) => setImmediate(resolve));

test("only the local server's socket is filtered", () => {
  // Arrange
  const port = 4100;
  // Act
  const filter = socketFilter(port);
  // Assert
  assert.deepEqual(filter, { urls: ["ws://127.0.0.1:4100/*"] });
});

test("a socket opened before the server is ready waits for it", async () => {
  // Arrange
  const web = fakeWebRequest();
  let markReady;
  holdGameSocket(web, 4100, new Promise((resolve) => (markReady = resolve)));
  let answer = null;
  web.request().then((value) => (answer = value));
  await tick();
  assert.equal(answer, null);
  // Act
  markReady();
  await tick();
  // Assert
  assert.deepEqual(answer, {});
});

test("a socket opened after the server is ready passes at once", async () => {
  // Arrange
  const web = fakeWebRequest();
  holdGameSocket(web, 4100, Promise.resolve());
  await tick();
  // Act
  const answer = await web.request();
  // Assert
  assert.deepEqual(answer, {});
});

test("a server that never becomes ready cancels the socket", async () => {
  // Arrange
  const web = fakeWebRequest();
  const failed = Promise.reject(new Error("game server exited during startup"));
  holdGameSocket(web, 4100, failed);
  // Act
  const answer = await web.request();
  // Assert
  assert.deepEqual(answer, { cancel: true });
});
