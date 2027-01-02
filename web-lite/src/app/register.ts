// Registration goes to the account service of the game server the page plays
// on (docs: server `ws/portal_auth.rs`); the form and the reading of its
// answer are shared Rust.
import { register_answer, register_path, register_request } from '../generated/facade/xlqy_web_facade.js';
import { gameServerUrl } from './config';

export async function registerAccount(account: string, qq: string, password: string): Promise<{ ok: boolean; message: string }> {
  const origin = new URL(gameServerUrl()).origin.replace(/^ws/, 'http');
  let status = 0;
  let body = '';
  try {
    const response = await fetch(`${origin}${register_path()}`, {
      method: 'POST', credentials: 'omit', redirect: 'error', signal: AbortSignal.timeout(15000),
      headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
      body: register_request(account.trim(), qq.trim(), password),
    });
    status = response.status;
    body = await response.text();
  } catch {
    body = '网络不通，请稍后再试';
  }
  const answer = register_answer(status, body);
  const read = { ok: answer.ok, message: answer.message };
  answer.free();
  return read;
}
