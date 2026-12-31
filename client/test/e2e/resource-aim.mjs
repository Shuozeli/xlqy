/**
 * The middle of the drawn frame of `entity` (a row of `xlqy_render().entities`)
 * on the 800x600 view. Clicks are judged against that frame, so a small herb
 * is missed by a fixed height above the feet. The Python suites have the same
 * rule in `gameplay_browser/resource_aim.py`.
 */
export function bodyPoint(entity) {
  const { min, max } = entity.pick_frame;
  return {
    x: Math.round(400 + entity.screen_x + (min[0] + max[0]) / 2 - entity.world_x),
    y: Math.round(300 + entity.screen_y + (min[1] + max[1]) / 2 - entity.world_y),
  };
}
