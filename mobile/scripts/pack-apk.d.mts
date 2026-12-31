export interface PackEntry {
  key: string;
  shard: number;
  offset: number;
  length: number;
  mime: number;
}
export interface PackSummary {
  webFiles: number;
  webBytes: number;
  packedFiles: number;
  shardCount: number;
  packBytes: number;
  digest: string;
}
export declare const MAGIC: string;
export declare const VERSION: number;
export declare const MAX_SHARD_BYTES: number;
export declare const MIME: { octet: number; webp: number; png: number; jpeg: number; mp3: number; wav: number };
export declare function mimeOf(file: string): number;
export declare function isJsonPath(file: string): boolean;
export declare function offOriginUrls(text: string, allowLocal?: boolean): string[];
export declare function encodeIndex(entries: PackEntry[], shardCount: number): Uint8Array;
export declare function decodeIndex(buf: Uint8Array): { version: number; shardCount: number; entries: PackEntry[] };
export declare function packWebTree(opts: {
  tree: string;
  out: string;
  allowLocal?: boolean;
}): PackSummary;
export declare const ANDROID_SHELL: number;
