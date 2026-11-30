# Item icon provenance and regression guard

## Purpose

Inventory icons must preserve a one-to-one relationship across four layers:

1. the original item declaration and its inventory-state `*_2.img` path;
2. the winning entry in the original BIG patch stack;
3. the generated PNG identified by `item-visual/<stable-id>`;
4. the runtime asset registry and `/asset/{id}` response.

The original failure was caused by treating the embedded BIG filename list as
parallel to the BIG index. The index is sorted by `FileId`; the filename list
is not. Positional zipping therefore assigned valid images to the wrong names,
and a manifest generated from the same bad pairing could appear internally
consistent.

## Source contract

`tools/item_icon_source.py` reads the BIG bytes directly. For every archive it:

- decodes the filename list as strict UTF-8;
- computes the ASCII-case-folded FNV-1a `FileId` from the original path bytes;
- requires the filename IDs and index IDs to form an exact bijection;
- resolves payloads by `FileId`, never by position;
- applies the source patch order `item -> item2 -> item3 -> item4`, where the
  later archive wins.

The checked-in `tools/item-icon-source-lock.json` pins archive/config/catalogue
hashes, every filename/FileId/content mapping digest, all overlay collisions,
and the raw IMG and decoded RGBA pixel hashes for every resolved inventory
visual. It records 2,460 archive entries, 2,205 unique overlay paths, 255
collisions (244 content-changing), 1,145 resolved visuals, and 16 explicitly
missing visuals.

`tools/rebuild_item_icon_mapping.py` decodes frame zero from BIG entry bytes,
builds every PNG in a staging directory, and publishes the asset directory,
manifest, and an explicitly refreshed source lock as one rollback-protected
bundle. It never consumes a previously extracted directory.

## Independent verification

`tools/check_item_icon_mapping.py` does not import the generator or its BIG
reader. The fast audit checks the complete catalogue, stable IDs, source lock,
manifest, all PNG hashes/dimensions/pixels, and every item registry entry. The
PNG pixel hash is compared with the source lock, so swapping two PNGs and also
updating their manifest hashes still fails.

With `--source-root`, the deep audit independently reparses all four BIG files,
reconstructs the overlay and collisions, and decodes all 1,145 source images
with the repository's legacy `img_decode.py`. This second implementation must
match the source lock and generated PNGs exactly.

The Rust BIG readers in `xlqy2/crates/bigfile` and
`xlqy2/crates/blade_engine` enforce the same filename/FileId bijection and fail
closed; they no longer pair index entries and names by position. The game
server also validates the entire asset registry before binding its listeners.

## Routine checks

From the repository root, with the original BIG LFS objects materialized:

```sh
uv run --with pillow==12.3.0 python -m unittest discover \
  -s xlqy-game/tools/tests -p 'test_*.py'

uv run --with pillow==12.3.0 python \
  xlqy-game/tools/check_item_icon_mapping.py \
  --catalogue xlqy3/data/items/catalogue.json \
  --source-lock xlqy-game/tools/item-icon-source-lock.json \
  --manifest xlqy-game/tools/item-icon-mapping.json \
  --registry xlqy-game/assets/asset-registry.json \
  --assets xlqy-game/assets/items \
  --source-root .

uv run --with pillow==12.3.0 python \
  xlqy-game/tools/rebuild_item_icon_mapping.py \
  --source-root . \
  --catalogue xlqy3/data/items/catalogue.json \
  --output xlqy-game/assets/items \
  --manifest xlqy-game/tools/item-icon-mapping.json \
  --source-lock xlqy-game/tools/item-icon-source-lock.json \
  --registry xlqy-game/assets/asset-registry.json \
  --check
```

The `item-icons.yml` workflow performs these checks, the Python fault-injection
tests, and the Rust fail-closed reader tests. `client/test/session-pwright.sh`
runs the fast all-item audit before opening the dedicated Chrome CDP profile,
then verifies that the live newcomer inventory renders decoded images from the
matching asset IDs.

## Updating original sources

Do not refresh the source lock merely to make a failing check green. When an
original BIG, patch configuration, or catalogue intentionally changes:

1. review the archive hash, overlay collision, resolved/missing, and per-visual
   provenance differences;
2. run the generator with `--write --refresh-source-lock` only after that
   review;
3. inspect the source lock, manifest, registry, and PNG diff together;
4. run the independent deep audit and browser session test before committing.

The source lock and manifest are offline declarations. They must never be
served as production game data; runtime structured data remains FlatBuffers.
