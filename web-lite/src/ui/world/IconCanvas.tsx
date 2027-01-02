import { useEffect, useRef } from 'preact/hooks';
import { drawIcon } from '../../art';

/** A procedural icon (no bitmap), drawn once per key. */
export function IconCanvas({ iconKey, label }: { iconKey: string; label: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = canvas.height = Math.round(34 * dpr);
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.scale(dpr, dpr);
    drawIcon(ctx, 34, iconKey);
  }, [iconKey]);
  return <canvas ref={ref} aria-label={label} role="img" />;
}
