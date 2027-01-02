export const CRAFT_SLOT_COUNT = 32;
export const BAG_SLOT_COUNT = 1000;

function inventoryState(render) {
  return render?.inventory_state ?? render?.inventoryState ?? {};
}

export function containerItemQuantity(render, container, itemName) {
  const items = inventoryState(render)?.[container] ?? [];
  return items
    .filter((item) => item?.name === itemName)
    .reduce((total, item) => total + Number(item.quantity ?? 0), 0);
}

export function craftWorkflowItemQuantity(render, itemName) {
  const inventory = inventoryState(render);
  const cursorQuantity = inventory.cursor?.name === itemName
    ? Number(inventory.cursor.quantity ?? 0)
    : 0;
  return containerItemQuantity(render, 'bag', itemName)
    + containerItemQuantity(render, 'craft', itemName)
    + cursorQuantity;
}

export function findContainerItemSlot(render, container, itemName) {
  return (inventoryState(render)?.[container] ?? [])
    .find((item) => item?.name === itemName && Number(item.quantity ?? 0) > 0) ?? null;
}

export function firstEmptyContainerSlot(render, container, capacity) {
  const occupied = new Set((inventoryState(render)?.[container] ?? [])
    .map((item) => Number(item?.index))
    .filter(Number.isInteger));
  for (let index = 0; index < capacity; index += 1) {
    if (!occupied.has(index)) return index;
  }
  return null;
}

export function completedCraftFailure(render, action, recipe) {
  const result = render?.window?.life_skill?.result;
  return result?.action === action
    && result?.recipe === recipe
    && render.window.life_skill.phase === 'completed'
    && result.ok !== true
    ? result
    : null;
}
