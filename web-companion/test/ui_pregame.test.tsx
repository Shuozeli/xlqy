// @vitest-environment happy-dom
import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { App } from '../src/ui/App';
import { Providers } from '../src/ui/Root';
import { FakeFacade, FakeSocket } from './support/fakes';
import { systemLocale } from '../src/platform/locale_pref';

function renderLogin() {
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade,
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
    await user.type(screen.getByLabelText('密码'), 'pw1');
    await user.type(screen.getByLabelText('确认密码'), 'pw1');

    // Act
    await user.click(screen.getByRole('button', { name: '注册并登录' }));

    // Assert
    expect(facade.calls).toContain('account:newbie');
    expect(facade.calls.at(-1)).toBe('register');
  });

  it('keeps 注册 disabled while the passwords differ', async () => {
    // Arrange
    const { user } = renderLogin();
    await user.click(screen.getByText('注册新账号'));
    await user.type(screen.getByLabelText('密码'), 'pw1');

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
