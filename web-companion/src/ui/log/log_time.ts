// Display helper only: 日志 time as local 月-日 时:分:秒.
const pad = (value: number) => String(value).padStart(2, '0');

export function logTime(unixSeconds: number): string {
  const at = new Date(unixSeconds * 1000);
  return `${pad(at.getMonth() + 1)}-${pad(at.getDate())} ${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`;
}
