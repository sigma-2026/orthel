/**
 * Deterministic string -> stable non-zero `u32` ID registry.
 *
 * Keeps string-keyed canvas nodes (React Flow / Vue Flow) mapped to identical
 * numeric `Node::id`s across incremental edits so Mental-Map matching works
 * reliably even when nodes are inserted, deleted, or reordered.
 */
export class StableIdRegistry {
  readonly #strToNum = new Map<string, number>();
  #nextId = 1;

  /** Return the stable numeric ID for `key`, allocating a new one if unseen. */
  getOrAllocate(key: string): number {
    let id = this.#strToNum.get(key);
    if (id === undefined) {
      id = this.#nextId++;
      this.#strToNum.set(key, id);
    }
    return id;
  }

  /** Clear all tracked ID mappings. */
  clear(): void {
    this.#strToNum.clear();
    this.#nextId = 1;
  }

  /** Number of tracked IDs. */
  get size(): number {
    return this.#strToNum.size;
  }
}
