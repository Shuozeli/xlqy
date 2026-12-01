// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape region map and one-tap auto-navigation panel.
// M3: the map backdrop comes from the mobile atlas (the original minimap JPEGs are not shipped).

import type { GameDriver, Snapshot } from '../app/driver';

export interface WorldMapPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

export function WorldMapPanel({ driver, snap, onClose }: WorldMapPanelProps) {
  const nav = snap.view.play?.navigation;
  const mapName = nav?.map || snap.view.sheet?.map || '杭州城';
  const npcs = nav?.map_npcs.map((n) => ({ name: n.name, mark: n.mark, where_text: n.where_text })) ?? [];

  return (
    <div className="panel-backdrop" data-panel="map" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">区域地图 · {mapName}</span>
            {nav?.status && (
              <span style={{ fontSize: 11.5, color: 'var(--accent-sage)' }}>{nav.status}</span>
            )}
          </div>
          <div style={{ display: 'flex', gap: 6 }}>
            {nav?.active && (
              <button
                type="button"
                className="ti-btn ti-btn-coral"
                onClick={() => driver.act((f) => f.stop_travel())}
              >
                停止寻路
              </button>
            )}
            <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
              ×
            </button>
          </div>
        </div>

        <div className="panel-body">
          {/* Left: Genuine Original Map Artwork */}
          <div
            className="ti-card"
            style={{
              flex: 1.25,
              position: 'relative',
              overflow: 'hidden',
              background: '#111418',
              cursor: 'crosshair',
            }}
            onClick={(ev) => {
              const rect = ev.currentTarget.getBoundingClientRect();
              const rx = (ev.clientX - rect.left) / rect.width;
              const ry = (ev.clientY - rect.top) / rect.height;
              const mapScene = driver.readMapScene();
              if (!mapScene) return;
              const wx = Math.round(rx * mapScene.world_w);
              const wy = Math.round(ry * mapScene.world_h);
              driver.act((f) => f.walk_to_pos(wx, wy));
              onClose();
            }}
          >
            <div
              style={{
                position: 'absolute',
                inset: 0,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                fontSize: 22,
                fontWeight: 800,
                color: 'var(--ink-muted)',
              }}
            >
              {mapName}
            </div>
            <div
              style={{
                position: 'absolute',
                left: 10,
                bottom: 8,
                padding: '3px 8px',
                borderRadius: 6,
                background: 'rgba(14,15,19,0.82)',
                fontSize: 10.5,
                color: 'var(--ink-secondary)',
              }}
            >
              点击地图任意位置自动前往
            </div>
          </div>

          {/* Right: NPC Quick Auto-Nav List */}
          <div className="scroll-col" style={{ width: 224, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--ink-secondary)' }}>当前地图 NPC</div>
            {npcs.map((n, idx) => (
              <button
                key={`${n.name}-${idx}`}
                type="button"
                className="ti-card"
                style={{
                  padding: '8px 10px',
                  display: 'flex',
                  justifyContent: 'space-between',
                  alignItems: 'center',
                  flexShrink: 0,
                  cursor: 'pointer',
                  color: 'var(--ink-primary)',
                }}
                onClick={() => {
                  driver.act((f) => f.travel_to_map_npc(idx, true));
                  onClose();
                }}
              >
                <span style={{ fontWeight: 600 }}>
                  {n.mark ? <span style={{ color: 'var(--accent-sand)', marginRight: 4 }}>{n.mark}</span> : null}
                  {n.name}
                </span>
                <span className="tabular" style={{ fontSize: 10.5, color: 'var(--ink-secondary)' }}>
                  {n.where_text}
                </span>
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
