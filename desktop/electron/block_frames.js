// One frame of a block picture (`.xbp`, client package_assets/blocks), read
// and unpacked for the page, so that nothing of it is done on the game's only
// thread: the page gets the blocks the graphics card takes as they are.
//
// Only the frame's own part of the file is read. The files do not change
// while the game runs, so the table of each is read once.
//
// The answer is what the client's `blocks::raw::join` makes: the BC7 blocks,
// then a trailer with the box of the frame they were cut from.
//
// Pure Node (no Electron) so it can be unit tested with `node --test`.
"use strict";

const { promisify } = require("node:util");
const zlib = require("node:zlib");

const MAGIC = "XBP1";
const HEADER = 12;
const ENTRY = 16;
const BLOCK = 4;
const BLOCK_BYTES = 16;
const MAX_CHUNK = 256 * 1024;
const TRAILER_MAGIC = Buffer.from("XLQYBC7\0", "latin1");
const TRAILER = 32;
const MAX_TABLES = 8192;
// Entering a city asks for hundreds of frames at once; more at a time than
// there are threads only fill the memory.
const MAX_AT_WORK = 8;

// On libuv's own threads.
const unpack = zlib.zstdDecompress ? promisify(zlib.zstdDecompress) : null;

/** Whether this runtime can unpack the frames. */
const available = unpack !== null;

class Damaged extends Error {}

async function readExactly(handle, length, position) {
  const bytes = Buffer.allocUnsafe(length);
  const { bytesRead } = await handle.read(bytes, 0, length, position);
  if (bytesRead !== length) throw new Damaged("short file");
  return bytes;
}

async function readTable(handle) {
  const head = await readExactly(handle, HEADER, 0);
  if (head.toString("latin1", 0, 4) !== MAGIC) throw new Damaged("not a block picture");
  const [columns, rows, width, height] = [4, 6, 8, 10].map((at) => head.readUInt16LE(at));
  if (!columns || !rows || !width || !height) throw new Damaged("empty picture");
  const entries = await readExactly(handle, columns * rows * ENTRY, HEADER);
  return { columns, rows, width, height, entries };
}

/** `blocks` (with room for the trailer behind them) and the box they show. */
function withTrailer(blocks, sides) {
  const at = blocks.length - TRAILER;
  TRAILER_MAGIC.copy(blocks, at);
  sides.forEach((side, index) => blocks.writeUInt32LE(side, at + 8 + 4 * index));
  return blocks;
}

function clearFrame({ width, height }) {
  const blocks = Buffer.alloc(BLOCK_BYTES + TRAILER);
  blocks[0] = 0x40;
  return withTrailer(blocks, [0, 0, BLOCK, BLOCK, width, height]);
}

/** The chunks (u32 length, zstd frame) of `packed`, as views. */
function chunksOf(packed) {
  const chunks = [];
  for (let at = 0; at < packed.length; ) {
    if (at + 4 > packed.length) throw new Damaged("cut chunk");
    const length = packed.readUInt32LE(at);
    if (length === 0 || at + 4 + length > packed.length) throw new Damaged("cut chunk");
    chunks.push(packed.subarray(at + 4, at + 4 + length));
    at += 4 + length;
  }
  return chunks;
}

/** One frame of the picture behind `handle`; throws when it is damaged. */
async function unpackFrame(handle, table, column, row) {
  const { columns, rows, width: fullWidth, height: fullHeight, entries } = table;
  if (column >= columns || row >= rows) throw new Damaged("no such frame");
  const entry = (row * columns + column) * ENTRY;
  const [x, y, width, height] = [0, 2, 4, 6].map((at) => entries.readUInt16LE(entry + at));
  if (width === 0) return clearFrame(table);
  if (!height || width % BLOCK || height % BLOCK || x >= fullWidth || y >= fullHeight) throw new Damaged("bad box");
  // One byte for each pixel.
  const expected = width * height;
  const start = HEADER + entries.length + entries.readUInt32LE(entry + 8);
  const length = entries.readUInt32LE(entry + 12);
  if (length > 2 * expected + 1024) throw new Damaged("bad length");
  const chunks = chunksOf(await readExactly(handle, length, start));
  const parts = await Promise.all(chunks.map((chunk) => unpack(chunk, { maxOutputLength: MAX_CHUNK })));
  if (parts.reduce((sum, part) => sum + part.length, 0) !== expected) throw new Damaged("bad size");
  // Not from Node's shared pool: the whole buffer goes to the page.
  const blocks = Buffer.allocUnsafeSlow(expected + TRAILER);
  let at = 0;
  for (const part of parts) at += part.copy(blocks, at);
  return withTrailer(blocks, [x, y, width, height, fullWidth, fullHeight]);
}

class BlockFrames {
  /** `open(relative)` answers an open file of the content, or null. */
  constructor(open) {
    this.open = open;
    this.tables = new Map();
    this.atWork = 0;
    this.queue = [];
  }

  /** The frame's blocks, or null for a missing or damaged one; in the order asked for. */
  async read(relative, column, row) {
    if (this.atWork >= MAX_AT_WORK) await new Promise((go) => this.queue.push(go));
    else this.atWork += 1;
    try {
      return await this.readNow(relative, column, row);
    } finally {
      // The place goes to the next one, if any.
      const next = this.queue.shift();
      if (next) next();
      else this.atWork -= 1;
    }
  }

  async readNow(relative, column, row) {
    if (!available || !Number.isInteger(column) || !Number.isInteger(row) || column < 0 || row < 0) return null;
    let handle = null;
    try {
      handle = await this.open(relative);
      if (!handle) return null;
      let table = this.tables.get(relative);
      if (!table) {
        table = await readTable(handle);
        if (this.tables.size >= MAX_TABLES) this.tables.clear();
        this.tables.set(relative, table);
      }
      return await unpackFrame(handle, table, column, row);
    } catch {
      return null;
    } finally {
      if (handle) await handle.close().catch(() => {});
    }
  }
}

module.exports = { BlockFrames, MAX_AT_WORK, available };
