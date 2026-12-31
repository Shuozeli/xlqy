"""Real pointer/key input through the task-owned Pwright/Chrome session."""
import json
import os
import subprocess
import urllib.request
import uuid
from pathlib import Path
from urllib.parse import parse_qsl, urlencode, urlsplit, urlunsplit

WEBSOCKET_PREFLIGHT_JS = r"""
new Promise((resolve) => {
  const query = new URLSearchParams(window.location.search);
  const meta = (name) => document.querySelector(`meta[name="${name}"]`)?.content?.trim() || null;
  const explicit = query.get('ws-url') || meta('xlqy-ws-url');
  const hostname = query.get('server-hostname') || meta('xlqy-server-hostname') || location.hostname;
  const port = query.get('server-port') || meta('xlqy-server-port');
  const authority = port ? `${hostname}:${port}` : hostname;
  const url = explicit || `${location.protocol === 'https:' ? 'wss' : 'ws'}://${authority}/ws`;
  const observation = {url, origin: location.origin, opened: false, events: []};
  let finished = false;
  const finish = () => {
    if (finished) return;
    finished = true;
    resolve(observation);
  };
  const socket = new WebSocket(url);
  const timer = setTimeout(() => {
    observation.events.push('timeout');
    try { socket.close(); } catch (_) {}
    finish();
  }, 5000);
  socket.onopen = () => {
    clearTimeout(timer);
    observation.opened = true;
    observation.events.push('open');
    try { socket.close(1000, 'preflight'); } catch (_) {}
    finish();
  };
  socket.onerror = () => {
    clearTimeout(timer);
    observation.events.push('error');
    finish();
  };
  socket.onclose = (event) => {
    observation.events.push(`close:${event.code}`);
    if (!observation.opened) {
      clearTimeout(timer);
      finish();
    }
  };
})
""".strip()

DEFAULT_PWRIGHT_COMMAND_TIMEOUT_SECONDS = 60.0
PWRIGHT_TIMEOUT_GRACE_SECONDS = 15.0
# Browser E2E drives the Docker headless Chromium managed by
# tools/e2e/headless-chrome.sh (docs/e2e-headless-chrome.md). XLQY_CDP_URL
# selects another DevTools endpoint; the launcher then only checks it.
E2E_CHROME = str(
    Path(__file__).resolve().parents[3] / 'tools' / 'e2e' / 'headless-chrome.sh'
)
DEFAULT_CDP_ENDPOINT = (
    os.environ.get('XLQY_CDP_URL') or 'http://127.0.0.1:9223'
).rstrip('/')
PAINT_SETTLE_JS = r"""
new Promise((resolve) => {
  let finished = false;
  let firstFrame = null;
  let secondFrame = null;
  let fallback;
  const finish = (painted, reason) => {
    if (finished) return;
    finished = true;
    clearTimeout(fallback);
    if (!painted) {
      if (firstFrame !== null) cancelAnimationFrame(firstFrame);
      if (secondFrame !== null) cancelAnimationFrame(secondFrame);
    }
    resolve({painted, reason, visibility: document.visibilityState});
  };
  // A background tab does not receive rAF callbacks. Do not wait for one.
  if (document.visibilityState !== 'visible') {
    finish(false, 'hidden');
    return;
  }
  // Keep the two-frame settle in the normal case, but let subsequent typed
  // render/state assertions decide success when Chrome suppresses frames.
  fallback = setTimeout(() => finish(false, 'raf-timeout'), 150);
  firstFrame = requestAnimationFrame(() => {
    secondFrame = requestAnimationFrame(() => finish(true, 'two-raf'));
  });
})
""".strip()


def pwright_command_timeout(args):
    """Bound the CLI process beyond any explicit Pwright wait timeout."""
    try:
        timeout_index = args.index('--timeout')
        requested_seconds = int(args[timeout_index + 1]) / 1000
    except (ValueError, IndexError, TypeError):
        requested_seconds = 0
    return max(
        DEFAULT_PWRIGHT_COMMAND_TIMEOUT_SECONDS,
        requested_seconds + PWRIGHT_TIMEOUT_GRACE_SECONDS,
    )


def pin_locale(url, locale='zh'):
    """Add ``locale=`` to a game URL that does not choose a language.

    The client falls back to the browser language (English for the
    dedicated Chrome profile's en-US), so an unpinned scenario would run in
    English and miss every Chinese string it asserts. Scenarios that test
    English pass ``locale=en`` themselves.
    """
    parts = urlsplit(url)
    if parts.scheme not in ('http', 'https') or not parts.query:
        return url
    query = parse_qsl(parts.query, keep_blank_values=True)
    if any(key == 'locale' for key, _ in query):
        return url
    return urlunsplit(parts._replace(query=urlencode([*query, ('locale', locale)])))


# Browser-storage keys that make a returning page skip the typed login: the
# 记住登录状态 auto-entry (8de01aa43, client/crates/app/src/session/
# stored_login.rs) and the remembered account name (client/src/platform/web).
# The dedicated Chrome profile is shared by every harness, so a typed-login
# journey must start without them, as reconnect-pwright.py does.
REMEMBERED_LOGIN_KEYS = ('xlqy.remembered-login', 'xlqy.remembered-account')
FORGET_REMEMBERED_LOGIN_JS = (
    '(()=>{const keys=' + json.dumps(REMEMBERED_LOGIN_KEYS) + ';'
    'const present=keys.filter(k=>localStorage.getItem(k)!==null);'
    'keys.forEach(k=>localStorage.removeItem(k));return present;})()'
)


# Diagnostics for a timed-out wait: the page, the session screen, the map
# and HUD the render report holds, and the visible text.
PAGE_STATE_JS = (
    "(()=>{const o={href:location.href,ready:document.readyState};"
    "try{o.session=JSON.parse(window.xlqy_session_state())}catch(e){o.session=String(e)}"
    "try{const r=JSON.parse(window.xlqy_render());o.hud=r.hud&&r.hud.name;"
    "o.map=r.map&&{name:r.map.name,ready:r.map.ready}}catch(e){o.render=String(e)}"
    "o.text=(document.body&&document.body.innerText||'').slice(0,400);return o;})()"
)


# Chrome on a Mac takes a synthetic key without a character (Escape, Shift,
# F1) for its "About Google Chrome" menu item. The page it opens hides the
# game, which then gets no animation frames.
MAC_ABOUT_PAGE = 'chrome://settings/help'


def devtools(cdp, path):
    """A DevTools HTTP endpoint's answer (`/json/...`), as text."""
    with urllib.request.urlopen(cdp + path, timeout=5) as response:
        return response.read().decode('utf-8')


def close_mac_about_pages(cdp, fetch=devtools):
    """Close the pages a key press opened by accident; returns how many."""
    opened = [
        target['id']
        for target in json.loads(fetch(cdp, '/json/list'))
        if target.get('type') == 'page' and target.get('url', '').startswith(MAC_ABOUT_PAGE)
    ]
    for target in opened:
        fetch(cdp, '/json/close/' + target)
    return len(opened)


class GameBrowser:
    def __init__(self, work_dir, cdp=DEFAULT_CDP_ENDPOINT):
        self.work_dir = work_dir
        self.cdp = cdp.rstrip('/')
        self._mac = None

    def on_mac(self):
        """Whether this Chrome runs on a Mac (the Docker one runs on Linux)."""
        if self._mac is None:
            version = json.loads(devtools(self.cdp, '/json/version'))
            self._mac = 'Macintosh' in version.get('User-Agent', '')
        return self._mac

    def pw(self, *args):
        if len(args) >= 2 and args[0] in ('open', 'goto'):
            args = (args[0], pin_locale(args[1]), *args[2:])
        command = ['pwright', '--cdp', self.cdp, *args]
        timeout = pwright_command_timeout(args)
        try:
            completed = subprocess.run(
                command,
                cwd=self.work_dir,
                text=True,
                capture_output=True,
                check=False,
                timeout=timeout,
            )
        except subprocess.TimeoutExpired as error:
            raise RuntimeError(
                f"Pwright command timed out after {timeout:g}s: {command!r}\n"
                f"stdout:\n{error.stdout or ''}\nstderr:\n{error.stderr or ''}"
            ) from error
        if completed.returncode != 0:
            raise RuntimeError(
                f"Pwright command failed ({completed.returncode}): {command!r}\n"
                f"stdout:\n{completed.stdout}\nstderr:\n{completed.stderr}"
            )
        if args[0] == 'press' and self.on_mac() and close_mac_about_pages(self.cdp):
            self.activate()
        return completed.stdout.strip()

    def ev(self, expression):
        return json.loads(self.pw('eval', expression))

    def wait(self, expression, timeout_ms=45000):
        try:
            self.pw('wait-until', expression, '--timeout', str(timeout_ms))
        except RuntimeError as error:
            raise RuntimeError(f"{error}\npage state: {self.page_state()!r}") from error

    def page_state(self):
        """What the page shows when a wait times out (diagnostics only)."""
        try:
            return self.ev(PAGE_STATE_JS)
        except RuntimeError as error:  # the page itself may be gone
            return {"error": str(error)[:400]}

    def settle_paint(self):
        """Report whether two frames painted; never treat a fallback as paint."""
        observation = self.ev(PAINT_SETTLE_JS)
        if (
            not isinstance(observation, dict)
            or type(observation.get('painted')) is not bool
            or (observation['painted'] is True) != (observation.get('reason') == 'two-raf')
            or observation.get('reason') not in ('two-raf', 'raf-timeout', 'hidden')
        ):
            raise RuntimeError(f'invalid paint settle result: {observation!r}')
        return observation

    def activate(self):
        """Bring the task tab forward, with one bounded visibility reselect."""
        state = json.loads((Path(self.work_dir) / '.pwright/state.json').read_text())
        tab_id = state.get('active_tab')
        if not tab_id:
            raise RuntimeError(f'missing Pwright target for {self.work_dir}')
        last_error = None
        for attempt in range(2):
            try:
                self.pw('tab-select', tab_id)
            except RuntimeError as error:
                # Pwright can time out while reattaching a still-live CDP tab.
                # Retry the same recorded tab once; a truly closed tab still
                # fails, and we never open a replacement or claim a paint.
                if attempt or 'failed to reattach tab' not in str(error):
                    raise
                last_error = error
                continue
            try:
                self.pw('wait-until', "document.visibilityState==='visible'",
                        '--timeout', '3000')
            except RuntimeError as error:
                last_error = error
                continue
            paint = self.settle_paint()
            if paint.get('visibility') == 'visible':
                return
            last_error = RuntimeError(f'tab became hidden during paint settle: {paint!r}')
        try:
            diagnostic = self.ev("({visibility:document.visibilityState,"
                                 "focused:document.hasFocus(),"
                                 "ready:document.readyState})")
        except RuntimeError as error:
            diagnostic = {'diagnostic_error': str(error)}
        raise RuntimeError(
            f'tab {tab_id} did not become visible after one reselect: {diagnostic!r}'
        ) from last_error

    def websocket_preflight(self):
        """Prove the page's exact WebSocket endpoint accepts its browser Origin."""
        observation = self.ev(WEBSOCKET_PREFLIGHT_JS)
        if observation.get('opened') is not True:
            raise RuntimeError(f'WebSocket preflight failed: {observation}')
        return observation

    def click(self, identifier, secondary=False):
        # A control drawn by the click before this one (a tab page, a window
        # the previous click opened) appears in the semantic trace a frame or
        # two later; wait for it instead of reading the previous frame.
        self.pw('wait-until', "JSON.parse(window.xlqy_render()).ui_trace.nodes.some(n=>n.id==="
                + json.dumps(identifier) + "&&n.rect)", '--timeout', '10000')
        x, y = self.ev("(()=>{let n=JSON.parse(window.xlqy_render()).ui_trace.nodes.find(n=>n.id==="+json.dumps(identifier)+");if(!n?.rect)throw Error('missing control');let r=n.rect,c=document.querySelector('#game').getBoundingClientRect(),s=Math.min(c.width/800,c.height/600);return [Math.round(c.left+(c.width-800*s)/2+(r.x+r.width/2)/100*s),Math.round(c.top+(c.height-600*s)/2+(r.y+r.height/2)/100*s)];})()")
        self.pw('hover-at', str(x), str(y))
        self.settle_paint()
        self.pw('click-at', str(x), str(y), '--button', 'right' if secondary else 'left')

    def wheel_at(self, x, y, delta_y):
        """Send a real Pwright mouse wheel event at viewport coordinates."""
        package = (
            Path.home()
            / 'projects/shuozeli/applications/pwright/packages/pwright/src/index.mjs'
        )
        if not package.is_file():
            raise RuntimeError(f'missing local Pwright package: {package}')
        marker = uuid.uuid4().hex
        self.ev(
            'window.__xlqy_pwright_wheel_target='
            + json.dumps(marker)
            + ';true'
        )
        script = """
const { chromium } = await import(process.env.XLQY_PWRIGHT_PACKAGE);
const browser = await chromium.connectOverCDP(process.env.XLQY_CDP, {timeout: 5000});
try {
  const pages = browser.contexts().flatMap(context => context.pages());
  let page;
  for (const candidate of pages) {
    try {
      if (await candidate.evaluate(marker => window.__xlqy_pwright_wheel_target === marker, process.env.XLQY_PAGE_MARKER)) {
        page = candidate;
        break;
      }
    } catch {}
  }
  if (!page) throw new Error(`Pwright marked page not found: ${process.env.XLQY_PAGE_URL}`);
  await page.mouse.move(Number(process.env.XLQY_WHEEL_X), Number(process.env.XLQY_WHEEL_Y));
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.mouse.wheel(0, Number(process.env.XLQY_WHEEL_DELTA_Y));
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.evaluate(() => { delete window.__xlqy_pwright_wheel_target; });
} finally {
  await browser.close();
}
""".strip()
        environment = os.environ.copy()
        environment.update(
            {
                'XLQY_PWRIGHT_PACKAGE': package.as_uri(),
                'XLQY_CDP': self.cdp,
                'XLQY_PAGE_URL': self.ev('location.href'),
                'XLQY_PAGE_MARKER': marker,
                'XLQY_WHEEL_X': str(x),
                'XLQY_WHEEL_Y': str(y),
                'XLQY_WHEEL_DELTA_Y': str(delta_y),
            }
        )
        completed = subprocess.run(
            ['node', '--input-type=module', '--eval', script],
            cwd=self.work_dir,
            env=environment,
            text=True,
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            raise RuntimeError(
                f'Pwright wheel failed ({completed.returncode})\n'
                f'stdout:\n{completed.stdout}\nstderr:\n{completed.stderr}'
            )

    def register(self, account, password):
        """Fill in the register form with real keys, then log in with the
        account the form left in the login fields."""
        self.click('session.login.tab.register')
        for field, value in (('account', account), ('qq', '1008611'),
                             ('password', password), ('password2', password)):
            self.click('session.login.reg.' + field)
            for key in value:
                self.pw('press', key)
        self.click('session.login.reg.submit')
        try:
            self.click('session.login.submit')
        except RuntimeError as error:
            shown = self.ev("JSON.parse(window.xlqy_render()).ui_trace.nodes"
                            ".filter(n=>n.id.startsWith('session.login')).map(n=>n.text||n.id)")
            raise RuntimeError(f'the account was not registered: {shown}') from error

    def forget_remembered_login(self):
        """Drop remembered-login storage so the page shows the login screen.

        A page that loaded with a remembered login auto-enters the game, so
        it is reloaded once when a key was present; otherwise this is a no-op.
        """
        present = self.ev(FORGET_REMEMBERED_LOGIN_JS)
        if present:
            # The marker lives only on the old document, so the wait below
            # cannot be satisfied before the reload has replaced it.
            self.ev('window.__xlqy_forgot_login=true;location.reload();true')
            self.wait("!window.__xlqy_forgot_login && window.xlqy_ready===true"
                      " && document.visibilityState==='visible'")
        return present

    def reload_page(self):
        """Reload and wait for the new document's client.

        ``window.xlqy_ready`` is already true on the old document, so a plain
        reload-then-wait can pass before the reload replaces it and then act
        on the old (in-game) page. The marker lives only on the old document.
        """
        self.ev('window.__xlqy_reloading=true;location.reload();true')
        self.wait("!window.__xlqy_reloading && window.xlqy_ready===true"
                  " && document.visibilityState==='visible'")

    def wait_login_screen(self):
        """Wait until the login panel's controls are laid out.

        xlqy_ready turns true before the session screen settles (Connecting
        or a remembered-login resume can still be on screen), and the login
        controls appear in ui_trace one frame after the Login screen.
        """
        try:
            self.wait("JSON.parse(window.xlqy_session_state()).screen==='Login'"
                      " && JSON.parse(window.xlqy_render()).ui_trace.nodes"
                      ".some(n=>n.id==='session.login.clear'&&n.rect)")
        except RuntimeError as error:
            state = self.ev("window.xlqy_session_state?.() ?? null")
            raise RuntimeError(f"login screen never appeared; session state: {state}") from error

    def reach_login_screen(self):
        """Forget the remembered login, reload, and land on the Login screen.

        A resume-token refresh (SessionEffect::PersistLogin) that arrives
        between forgetting the key and the reload stores it again, and the
        new document then resumes straight into Game; forget and reload again.
        """
        for _ in range(3):
            self.ev(FORGET_REMEMBERED_LOGIN_JS)
            self.reload_page()
            self.pw('press', 'Shift')
            self.wait("['Login','Game'].includes(JSON.parse(window.xlqy_session_state()).screen)")
            if self.ev("JSON.parse(window.xlqy_session_state()).screen") == 'Login':
                break
        self.wait_login_screen()

    def login(self, account):
        self.reach_login_screen()
        self.click('session.login.clear')
        for identifier, value in [('account', account), ('password', 'playpass')]:
            self.click('session.login.'+identifier)
            for character in value:
                self.pw('press', character)
        self.click('session.login.submit')
        self.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
        self.click('session.character-select.enter')
        self.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
        self.ready()

    def ready(self, expect_enemy=False):
        # Rendering is a prerequisite, not an optional screenshot check.
        self.wait("(()=>{let r=JSON.parse(window.xlqy_render());return r.player.sprite_drawn&&r.map.ready;})()")
        # Do not stop at the player: broken NPC/monster sprites must abort all
        # later actions, even when the map and protagonist rendered correctly.
        self.wait("(()=>{let r=JSON.parse(window.xlqy_render()),a=r.actor_sprites;return a.failed>0||(r.actor_count>0&&a.loaded===r.actor_count&&a.loading===0&&a.not_loaded===0);})()")
        diagnostic = self.ev("(()=>{let r=JSON.parse(window.xlqy_render());return {counts:r.actor_sprites,unavailable:r.entities.filter(e=>!e.has_sprite||e.rendered_as!=='sprite').map(e=>({id:e.id,name:e.name,frame_url:e.frame_url})),enemies:r.entities.filter(e=>e.kind==='enemy').length};})()")
        assert diagnostic['counts']['failed'] == 0 and not diagnostic['unavailable'], diagnostic
        if expect_enemy:
            assert diagnostic['enemies'] > 0, 'expected a populated enemy map: ' + str(diagnostic)

    def record(self):
        return self.ev("(()=>{let r=JSON.parse(window.xlqy_render());return {player:r.player,inventory:r.inventory_state,last:r.last_action,ui:JSON.parse(window.xlqy_ui_state()),labels:r.ui_trace.nodes.filter(n=>n.id==='hud.top.state').map(n=>n.paint),wasm:performance.getEntriesByType('resource').map(r=>r.name).filter(n=>n.endsWith('.wasm'))}})()")
