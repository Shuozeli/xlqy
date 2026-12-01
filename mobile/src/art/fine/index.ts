// Fine (illustrated) scene painters, by material.
import type { Material } from '../material';
import { paintArchitecture } from './architecture';
import { paintNature } from './nature';
import { paintProp } from './props';
import type { FinePainter } from './types';

export type { FineBox, FineInput, FinePainter } from './types';
export { drawGroundCell, groundCacheKey } from './ground';

const BUILT = /桥|码头|栏杆|栅栏|湖拦|台阶|月台|^台|\/台/;

/** The painter for a material (and name); `null` keeps the flat material shader. */
export function finePainter(material: Material, name: string): FinePainter | null {
  if (BUILT.test(name)) return paintArchitecture;
  switch (material) {
    case 'building':
    case 'wall':
    case 'paving':
      return paintArchitecture;
    case 'water':
    case 'rock':
    case 'tree':
    case 'plant':
    case 'cloud':
    case 'shadow':
      return paintNature;
    case 'wood':
    case 'stone':
    case 'prop':
    case 'light':
      return paintProp;
    default:
      return null;
  }
}
