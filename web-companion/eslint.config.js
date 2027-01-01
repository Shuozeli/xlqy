import js from '@eslint/js';
import globals from 'globals';
import tseslint from 'typescript-eslint';

const noJsonNoHtml = [
  {
    selector: "JSXAttribute[name.name='dangerouslySetInnerHTML']",
    message: 'Render user text as React text nodes only (design §7 XSS).',
  },
  {
    selector: "MemberExpression[property.name='innerHTML'], MemberExpression[property.name='outerHTML']",
    message: 'No HTML injection; build DOM through React.',
  },
  {
    selector: "CallExpression[callee.property.name='json']",
    message: 'No JSON on the wire: game data is FlatBuffers only (AGENTS.md).',
  },
  {
    selector: "CallExpression[callee.object.name='JSON'][callee.property.name='parse']",
    message: 'No JSON on the wire: game data is FlatBuffers only (AGENTS.md).',
  },
  {
    selector: "CallExpression[callee.name='fetch']",
    message: 'No fetch of game data; the game server is reached only through the binary WebSocket.',
  },
];

export default tseslint.config(
  { ignores: ['dist/', 'src/generated/', 'node_modules/'] },
  js.configs.recommended,
  ...tseslint.configs.recommended,
  {
    files: ['src/**/*.{ts,tsx}'],
    languageOptions: { globals: globals.browser },
    rules: { 'no-restricted-syntax': ['error', ...noJsonNoHtml] },
  },
  {
    // Binary static assets and the dedicated account registration form.
    files: ['src/platform/static_asset.ts', 'src/platform/registration.ts'],
    rules: {
      'no-restricted-syntax': ['error', ...noJsonNoHtml.filter((rule) => !rule.selector.includes("callee.name='fetch'"))],
    },
  },
  {
    files: ['test/**/*.{ts,tsx,mjs}', 'scripts/**/*.mjs', '*.config.{js,ts}'],
    languageOptions: { globals: { ...globals.node, ...globals.browser } },
  },
);
