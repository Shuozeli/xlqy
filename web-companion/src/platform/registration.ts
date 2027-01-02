// Account service only. Gameplay always uses the binary game socket.
export function registrationPost(socketUrl: string) {
  const url = new URL('/api/auth/register', socketUrl.replace(/^ws/, 'http'));
  return (form: string) => fetch(url, {
    method: 'POST', credentials: 'omit', redirect: 'error', signal: AbortSignal.timeout(15000),
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: form,
  });
}
