export function Waiting({ text, onCancel }: { text: string; onCancel?: () => void }) {
  return (
    <main class="screen pregame" data-screen="waiting">
      <div class="emblem" aria-hidden="true" />
      <p class="spinner-text">{text}</p>
      {onCancel && (
        <button class="ghost" style={{ marginTop: '12px' }} data-action="cancel-auto-login" onClick={onCancel}>
          切换账号
        </button>
      )}
    </main>
  );
}
