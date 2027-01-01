// @vitest-environment happy-dom
import { readFileSync } from 'node:fs';
import { initSync, WebFacade } from '../src/generated/facade/xlqy_web_facade.js';
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { App } from '../src/ui/App';
import { Providers } from '../src/ui/Root';
import { FakeFacade, FakeSocket } from './support/fakes';
import { systemLocale } from '../src/platform/locale_pref';

function renderLogin() {
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade,
    register: async () => new Response("ok=1"),
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts: { load: () => null, save: () => {} },
  });
  render(
    <Providers driver={driver} env="test">
      <App />
    </Providers>,
  );
  return { facade, user: userEvent.setup() };
}

describe('注册', () => {
  it('registers with the typed account once both passwords match', async () => {
    // Arrange
    const { facade, user } = renderLogin();
    await user.click(screen.getByText('注册新账号'));
    await user.type(screen.getByLabelText('账号'), 'newbie');
    await user.type(screen.getByLabelText('QQ号'), '12345');
    await user.type(screen.getByLabelText('密码'), 'example123');
    await user.type(screen.getByLabelText('确认密码'), 'example123');

    // Act
    await user.click(screen.getByRole('button', { name: '注册并登录' }));

    // Assert
    expect(facade.calls).toContain('account:newbie');
    expect(facade.calls.slice(-3)).toEqual(['register', 'registered', 'submit']);
  });

  it('keeps 注册 disabled while the passwords differ', async () => {
    // Arrange
    const { user } = renderLogin();
    await user.click(screen.getByText('注册新账号'));
    await user.type(screen.getByLabelText('密码'), 'example123');

    // Act
    await user.type(screen.getByLabelText('确认密码'), 'pw2');

    // Assert
    expect(screen.getByText('两次输入的密码不一致')).toBeTruthy();
    expect(screen.getByRole('button', { name: '注册并登录' }).hasAttribute('disabled')).toBe(true);
  });
});

describe('语言', () => {
  it('switches the login page to English and remembers the choice', async () => {
    // Arrange
    const facade = new FakeFacade();
    const saved: string[] = [];
    const driver = new GameDriver({
      facade,
      url: 'ws://example.test/ws',
      createSocket: (url) => new FakeSocket(url),
      accounts: { load: () => null, save: () => {} },
      locales: { load: () => null, save: (code) => void saved.push(code) },
    });
    render(
      <Providers driver={driver} env="test">
        <App />
      </Providers>,
    );
    const user = userEvent.setup();

    // Act
    await user.click(screen.getByText('English'));

    // Assert
    expect(facade.calls).toContain('locale:en');
    expect(saved).toEqual(['en']);
    // The 登录 tab and the submit button both read Log in now.
    expect(screen.getAllByText('Log in').length).toBeGreaterThan(0);
  });

  it('applies the remembered language before the first login', () => {
    // Arrange
    const facade = new FakeFacade();

    // Act
    new GameDriver({
      facade,
      url: 'ws://example.test/ws',
      createSocket: (url) => new FakeSocket(url),
      accounts: { load: () => null, save: () => {} },
      locales: { load: () => 'en', save: () => {} },
    });

    // Assert
    expect(facade.locale()).toBe('en');
  });

  it('starts in the browser language on the first visit', () => {
    // Arrange
    const facade = new FakeFacade();

    // Act
    new GameDriver({
      facade,
      url: 'ws://example.test/ws',
      createSocket: (url) => new FakeSocket(url),
      accounts: { load: () => null, save: () => {} },
      locales: { load: () => null, save: () => {} },
      systemLanguage: 'en-US',
    });

    // Assert
    expect(facade.locale()).toBe('en');
  });

  it('keeps the remembered language over the browser language', () => {
    // Arrange
    const facade = new FakeFacade();

    // Act
    new GameDriver({
      facade,
      url: 'ws://example.test/ws',
      createSocket: (url) => new FakeSocket(url),
      accounts: { load: () => null, save: () => {} },
      locales: { load: () => 'zh', save: () => {} },
      systemLanguage: 'en-US',
    });

    // Assert
    expect(facade.locale()).toBe('zh');
  });

  it('maps browser language tags to the two languages', () => {
    // Arrange
    const tags = ['zh-CN', 'zh-TW', 'en-GB', 'fr', undefined];

    // Act
    const locales = tags.map((tag) => systemLocale(tag));

    // Assert
    expect(locales).toEqual(['zh', 'zh', 'en', 'en', 'en']);
  });
});

it('clears the visible password on cancellation and allows a fresh login', async () => {
  const driver = new GameDriver({
    facade: new WebFacade(null),
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts: { load: () => null, save: () => {} },
  });
  render(<Providers driver={driver} env="test"><App /></Providers>);
  const user = userEvent.setup();
  await user.type(screen.getByLabelText('账号'), 'example');
  const login = () => user.click(screen.getByRole('button', { name: '登录' }));
  await user.type(screen.getByLabelText('密码'), 'synthetic');
  await login();
  expect(driver.snapshot.screen).toBe(1);
  await user.click(screen.getByRole('button', { name: '取消' }));
  expect((screen.getByLabelText('密码') as HTMLInputElement).value).toBe('');
  await login();
  expect(driver.snapshot.screen).toBe(0);
  await user.type(screen.getByLabelText('密码'), 'fresh');
  await login();
  expect(driver.snapshot.screen).toBe(1);
});

beforeAll(() => {
  initSync({ module: readFileSync('src/generated/facade/xlqy_web_facade_bg.wasm') });
});

it('uses real registration validation and never attempts login after a refused registration', async () => {
  let posts = 0;
  let sockets = 0;
  const driver = new GameDriver({
    facade: new WebFacade(null),
    register: async () => {
      posts++;
      return new Response('ok=0&message=unavailable', { status: 409 });
    },
    url: 'ws://example.test/ws',
    createSocket: (url) => { sockets++; return new FakeSocket(url); },
    accounts: { load: () => null, save: () => {} },
  });
  driver.editAccount('example');
  driver.editPassword('synthetic');
  await expect(driver.submitRegistration('', 'synthetic')).rejects.toBeDefined();
  expect(posts).toBe(0);
  await expect(driver.submitRegistration('12345', 'synthetic')).rejects.toBeDefined();
  expect(posts).toBe(1);
  expect(sockets).toBe(0);
  expect(driver.snapshot.screen).toBe(0);
});
