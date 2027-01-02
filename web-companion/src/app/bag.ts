// Protocol v4, matching xlqy_core::BAG_PAGE_SLOTS and BAG_SLOT_COUNT.
// The server sends sparse rows. A row's slot stays global on every page.
export const BAG_PAGE_SIZE = 40;
export const STORE_CAPACITY = 50 * BAG_PAGE_SIZE;
export const BAG_CAPACITY = 25 * BAG_PAGE_SIZE;
