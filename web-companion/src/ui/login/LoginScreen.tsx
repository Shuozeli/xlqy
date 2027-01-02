// 登录 / 注册: same account as the desktop client. 注册 creates the account
// with the entered name and password, then continues like a login.
import { Alert, Button, Card, Checkbox, PasswordInput, SegmentedControl, Stack, Text, TextInput, Title } from '@mantine/core';
import { useState } from 'react';
import type { AppSnapshot } from '../../app/view_model';
import { useDriver } from '../store/driver_context';
import { t } from '../../app/i18n';
import { LanguageSwitch } from '../shell/LanguageSwitch';

export interface LoginScreenProps {
  readonly view: AppSnapshot;
  readonly busy: boolean;
}

export function LoginScreen({ view, busy: connecting }: LoginScreenProps) {
  const driver = useDriver();
  const [mode, setMode] = useState<'login' | 'register'>('login');
  const [password, setPassword] = useState('');
  const [repeat, setRepeat] = useState('');
  const [qq, setQq] = useState('');
  const [sending, setSending] = useState(false);
  const [error, setError] = useState('');
  const busy = connecting || sending;
  const registering = mode === 'register';
  // Typing the password twice is a form convenience; the account rules are checked in Rust/server.
  const mismatch = registering && repeat !== '' && repeat !== password;
  return (
    <div className="xl-center">
      <Card withBorder radius="lg" padding="lg" className="xl-narrow">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            if (busy) return;
            if (registering) {
              if (repeat !== password) return;
              setSending(true);
              setError('');
              void driver.submitRegistration(qq, repeat).catch((reason: unknown) => {
                setError(typeof reason === 'string' ? reason : t('注册失败，请检查网络后重试'));
              }).finally(() => setSending(false));
            } else {
              driver.submitLogin();
            }
          }}
        >
          <Stack>
            <div>
              <Title order={2}>{t('仙侣奇缘2')}</Title>
              <Text c="dimmed" size="sm">
                {t('网页版 · 与客户端使用同一账号')}
              </Text>
            </div>
            <LanguageSwitch disabled={busy} />
            <SegmentedControl
              fullWidth
              value={mode}
              disabled={busy}
              onChange={(value) => {
                setMode(value === 'register' ? 'register' : 'login');
                setError('');
              }}
              data={[
                { value: 'login', label: driver.t('登录') },
                { value: 'register', label: t('注册新账号') },
              ]}
            />
            <TextInput
              label={t("账号")}
              name="account"
              autoComplete="username"
              value={view.account}
              disabled={busy}
              onChange={(event) => driver.editAccount(event.currentTarget.value)}
            />
            {registering && (
              <TextInput label={t('QQ号')} name="qq" inputMode="numeric" disabled={busy}
                value={qq} onChange={(e) => setQq(e.currentTarget.value)} />
            )}
            <PasswordInput
              label={t("密码")}
              name="password"
              autoComplete={registering ? 'new-password' : 'current-password'}
              disabled={busy}
              value={password}
              onChange={(event) => {
                setPassword(event.currentTarget.value);
                driver.editPassword(event.currentTarget.value);
              }}
            />
            {registering && (
              <PasswordInput
                label={t("确认密码")}
                name="password-repeat"
                autoComplete="new-password"
                disabled={busy}
                value={repeat}
                error={mismatch ? t('两次输入的密码不一致') : undefined}
                onChange={(event) => setRepeat(event.currentTarget.value)}
              />
            )}
            <Checkbox
              label={driver.t('记住账号')}
              name="remember"
              checked={view.rememberAccount}
              disabled={busy}
              onChange={() => driver.toggleRemember()}
            />
            <Checkbox
              label={driver.t('记住登录状态')}
              name="remember-login"
              checked={view.rememberLogin}
              disabled={busy}
              onChange={() => driver.toggleRememberLogin()}
            />
            {registering ? (
              <Button type="submit" name="register" loading={busy} disabled={repeat !== password}>
                {t('注册并登录')}
              </Button>
            ) : (
              <Button type="submit" name="login" loading={busy}>
                {t('登录')}
              </Button>
            )}
            {error && <Alert color="red" role="alert">{error}</Alert>}
            {connecting && (
              <Button type="button" variant="default" name="cancel" onClick={() => driver.logout()}>
                {driver.t('取消')}
              </Button>
            )}
            {view.status !== '' && (
              <Alert variant="light" color={busy ? 'blue' : 'orange'} role="status">
                {view.status}
              </Alert>
            )}
            <Text size="xs" c="dimmed">
              {t('新登录会让另一端下线。只记住账号名，不保存密码。')}
            </Text>
          </Stack>
        </form>
      </Card>
    </div>
  );
}
