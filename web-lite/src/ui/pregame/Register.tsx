import { useState } from 'preact/hooks';
import type { GameDriver } from '../../app/driver';
import { registerAccount } from '../../app/register';

/** 注册账号: the same account service and rules as the full client. */
export function Register({ driver, onClose }: { driver: GameDriver; onClose: () => void }) {
  const [account, setAccount] = useState('');
  const [qq, setQq] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [sending, setSending] = useState(false);
  const [message, setMessage] = useState('');
  const submit = async () => {
    if (sending) return;
    if (password !== again) {
      setMessage('两次输入的密码不一致');
      return;
    }
    setSending(true);
    setMessage('');
    const answer = await registerAccount(account, qq, password);
    setSending(false);
    if (!answer.ok) {
      setMessage(answer.message);
      return;
    }
    driver.registerAndLogin(account, password);
  };
  const field = (name: string, label: string, value: string, set: (v: string) => void, extra: object = {}) => (
    <label>
      {label}
      <input name={name} value={value} onInput={(e) => set(e.currentTarget.value)} {...extra} />
    </label>
  );
  return (
    <form class="card form" data-form="register" onSubmit={(event) => { event.preventDefault(); void submit(); }}>
      {field('reg-account', '账号（3–30 位字母、数字或下划线）', account, setAccount, { autocomplete: 'username', maxLength: 30 })}
      {field('reg-qq', '联系 QQ（必填，找回密码时用来核对）', qq, setQq, { inputMode: 'numeric', maxLength: 12 })}
      {field('reg-password', '密码（6–30 位）', password, setPassword, { type: 'password', autocomplete: 'new-password', maxLength: 30 })}
      {field('reg-password2', '再输一次密码', again, setAgain, { type: 'password', autocomplete: 'new-password', maxLength: 30 })}
      {message && <p class="status" role="alert">{message}</p>}
      <button class="primary" type="submit" data-action="register-submit" disabled={sending}>{sending ? '注册中…' : '注册并登录'}</button>
      <button class="ghost" type="button" data-action="register-back" onClick={onClose}>返回登录</button>
    </form>
  );
}
