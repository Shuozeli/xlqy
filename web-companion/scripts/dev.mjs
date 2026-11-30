// Start Vite (dev, or `--preview` for the built dist) bound to this host's
// Tailscale IP, and print the MagicDNS URL (~/AGENTS.md server rules).
// Falls back to 0.0.0.0 only when Tailscale is unavailable.
import { execFileSync, spawn } from 'node:child_process';

const preview = process.argv.includes('--preview');
const port = process.env.PORT ?? (preview ? '5318' : '5317');

function tailscale(args) {
  try {
    return execFileSync('tailscale', args, { encoding: 'utf8' }).trim();
  } catch {
    return '';
  }
}

const ip = process.env.TAILSCALE_IP ?? tailscale(['ip', '-4']).split('\n')[0] ?? '';
let host = process.env.TAILSCALE_HOST ?? '';
if (!host) {
  // Local CLI status (dev tooling only; never game data or a serving path).
  const status = tailscale(['status', '--json']);
  try {
    host = (JSON.parse(status).Self?.DNSName ?? '').replace(/\.$/, '');
  } catch {
    host = '';
  }
}
const bind = ip || '0.0.0.0';
const args = [preview ? 'preview' : 'dev', '--host', bind, '--port', port, '--strictPort'];
console.log(`[web-companion] http://${host || bind}:${port}/  (bound to ${bind})`);
const child = spawn('pnpm', ['exec', 'vite', ...args], { stdio: 'inherit' });
child.on('exit', (code) => process.exit(code ?? 0));
