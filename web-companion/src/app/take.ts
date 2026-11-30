/** Copy fields of a wasm-bindgen object and free it. */
export function take<T extends { free(): void }, R>(value: T, copy: (value: T) => R): R {
  try {
    return copy(value);
  } finally {
    value.free();
  }
}
