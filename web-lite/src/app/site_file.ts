// Site data files (map frames, layout tables) ship gzipped as `<name>.gz` and
// are unpacked here: hosts do not compress `.fbs` / `.bin` on their own, and
// small downloads are the point of this client.
export async function fetchSiteFile(path: string): Promise<Uint8Array<ArrayBuffer>> {
  // BASE_URL ends with a slash; the page may live below a path.
  const url = `${import.meta.env.BASE_URL}${path.replace(/^\//, '')}.gz`;
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  const bytes = new Uint8Array(await response.arrayBuffer());
  // A host may already have unpacked it (Content-Encoding: gzip).
  if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) return bytes;
  const unpacked = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'));
  return new Uint8Array(await new Response(unpacked).arrayBuffer());
}
