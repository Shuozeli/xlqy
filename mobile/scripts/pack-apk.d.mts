export interface PackEntry {
  key: string;
  shard: number;
  offset: number;
  length: number;
  mime: number;
}
export declare const MAGIC: string;
export declare const VERSION: number;
export declare const MAX_SHARD_BYTES: number;
export declare const MIME: { octet: number; webp: number; png: number; jpeg: number; mp3: number; wav: number };
export declare function mimeOf(file: string): number;
export declare function isJsonPath(file: string): boolean;
export declare function offOriginUrls(text: string): string[];
export declare function encodeIndex(entries: PackEntry[], shardCount: number): Uint8Array;
export declare function decodeIndex(buf: Uint8Array): { version: number; shardCount: number; entries: PackEntry[] };
