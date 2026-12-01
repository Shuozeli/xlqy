import type { AppView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';

export function Login({ driver, view }: { driver: GameDriver; view: AppView }) {
  return (
    <main class="screen pregame" data-screen="login">
      <div class="emblem" aria-hidden="true" />
      <h1 class="title">仙侣奇缘</h1>
      <form
        class="card form"
        onSubmit={(event) => {
          event.preventDefault();
          driver.act((f) => f.submit_login());
        }}
      >
        <label>
          账号
          <input
            name="account"
            autocomplete="username"
            value={view.account}
            onInput={(e) => driver.act((f) => f.edit_account(e.currentTarget.value))}
          />
        </label>
        <label>
          密码
          <input
            name="password"
            type="password"
            autocomplete="current-password"
            onInput={(e) => driver.act((f) => f.edit_password(e.currentTarget.value))}
          />
        </label>
        <label class="check">
          <input type="checkbox" checked={view.remember_account} onChange={() => driver.act((f) => f.toggle_remember())} />
          记住账号
        </label>
        <label class="check">
          <input type="checkbox" checked={view.remember_login} onChange={() => driver.act((f) => f.toggle_remember_login())} />
          记住登录状态
        </label>
        {view.status && <p class="status" role="status">{view.status}</p>}
        <button class="primary" type="submit" data-action="login">登录</button>
        <button class="ghost" type="button" data-action="register" onClick={() => driver.act((f) => f.submit_registration())}>
          注册新账号
        </button>
      </form>
    </main>
  );
}
