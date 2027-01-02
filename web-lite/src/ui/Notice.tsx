import { useState } from 'preact/hooks';
import { storage } from '../app/storage';

const SEEN_KEY = 'xlqy_lite_notice_seen';

/** What this client is: said plainly on the login page and once in the world. */
export function LoginNotice() {
  return (
    <aside class="lite-notice" data-lite-notice="login">
      <b>极简网页版：像素画面，省流量</b>
      <p>这里没有游戏原来的图片和声音，人物、怪物、房子都是重新画的像素小图，比较简单，和正式客户端的样子差很多。</p>
      <p>好处是不用下载客户端，手机和电脑打开就能玩。账号、角色和正式客户端是同一个。</p>
    </aside>
  );
}

export function WorldNotice() {
  const [open, setOpen] = useState(() => storage.get(SEEN_KEY) !== '1');
  if (!open) return null;
  return (
    <aside class="lite-banner" data-lite-notice="world">
      <span>极简版：像素画面，比较简单，省流量。要看原画面请用正式客户端。</span>
      <button
        class="chip"
        data-action="dismiss-notice"
        onClick={() => {
          storage.set(SEEN_KEY, '1');
          setOpen(false);
        }}
      >
        知道了
      </button>
    </aside>
  );
}
