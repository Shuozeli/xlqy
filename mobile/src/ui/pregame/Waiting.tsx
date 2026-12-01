export function Waiting({ text }: { text: string }) {
  return (
    <main class="screen pregame" data-screen="waiting">
      <div class="emblem" aria-hidden="true" />
      <p class="spinner-text">{text}</p>
    </main>
  );
}
