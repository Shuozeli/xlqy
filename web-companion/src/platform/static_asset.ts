// Static typed assets from this site (never the game server, never JSON):
// the current map's navigation file `nav/<content hash>.fbs` (a FlatBuffers
// `WebMapNavDigest`: obstacle bits + NPC placements, a few hundred bytes).
export async function fetchStaticBytes(path: string): Promise<Uint8Array> {
  if (!/^nav\/[0-9a-f]{16}\.fbs$/.test(path)) throw new Error(`unexpected asset ${path}`);
  const response = await fetch(new URL(path, document.baseURI), { credentials: 'omit', cache: 'no-cache', signal: AbortSignal.timeout(12000) });
  if (!response.ok) throw new Error(`asset ${path}: ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}
