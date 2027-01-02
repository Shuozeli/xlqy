import { useRef, useState } from 'preact/hooks';
import { stickVector } from '../../world/stick';

/** A floating joystick; reports a unit vector while held, null on release. */
export function Stick({ onChange }: { onChange: (v: [number, number] | null) => void }) {
  const base = useRef<HTMLDivElement>(null);
  const [knob, setKnob] = useState<[number, number]>([0, 0]);
  const pointer = useRef<number | null>(null);
  const move = (event: PointerEvent) => {
    const rect = base.current!.getBoundingClientRect();
    const radius = rect.width / 2;
    const v = stickVector(event.clientX - rect.left - radius, event.clientY - rect.top - radius, radius * 0.7);
    setKnob([v[0] * radius * 0.7, v[1] * radius * 0.7]);
    onChange(v);
  };
  const end = () => {
    pointer.current = null;
    setKnob([0, 0]);
    onChange(null);
  };
  return (
    <div
      ref={base}
      class="stick"
      data-hud="stick"
      onPointerDown={(e) => {
        pointer.current = e.pointerId;
        (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
        move(e);
      }}
      onPointerMove={(e) => pointer.current === e.pointerId && move(e)}
      onPointerUp={end}
      onPointerCancel={end}
    >
      <i style={{ transform: `translate(${knob[0]}px, ${knob[1]}px)` }} />
    </div>
  );
}
