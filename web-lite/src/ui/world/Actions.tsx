/** Thumb cluster: 施放 (selected quick skill) plus ring buttons. */
export interface ActionButton {
  key: string;
  label: string;
  active?: boolean;
  run: () => void;
}

const RING = [
  [-96, -8],
  [-84, -66],
  [-30, -104],
];

export function Actions({ onCast, buttons }: { onCast: () => void; buttons: ActionButton[] }) {
  return (
    <div class="actions-cluster" data-hud="actions">
      {buttons.slice(0, RING.length).map((b, i) => (
        <button key={b.key} class={b.active ? 'round on' : 'round'} data-action={b.key} style={{ right: `${-RING[i][0]}px`, bottom: `${-RING[i][1]}px` }} onClick={b.run}>
          {b.label}
        </button>
      ))}
      <button class="cast" data-action="cast" onClick={onCast}>施放</button>
    </div>
  );
}
