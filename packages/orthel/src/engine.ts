import { decodeResponse, decodeResponseView, encodeRequest } from "./codec.js";
import { OrthelError } from "./errors.js";
import { OTHL_VERSION, WASM_STATUS } from "./protocol.js";
import type {
  LayoutRunner,
  OrthelGraph,
  OrthelOptions,
  OrthelResult,
  OrthelResultView,
  PreviousLayout,
} from "./types.js";

interface OrthelWasmExports {
  memory: WebAssembly.Memory;
  orthel_abi_version(): number;
  orthel_alloc(len: number): number;
  orthel_dealloc(ptr: number, len: number): void;
  orthel_layout(ptr: number, len: number): number;
  orthel_result_ptr(): number;
  orthel_result_len(): number;
}

export type WasmSource = BufferSource | Response | Promise<Response> | WebAssembly.Module;

/**
 * Reusable synchronous handle to an instantiated `orthel.wasm` module.
 * Instantiates in sub-millisecond time due to the <100KB binary footprint.
 */
export class OrthelEngine implements LayoutRunner {
  readonly #exports: OrthelWasmExports;

  constructor(instance: WebAssembly.Instance) {
    const exports = instance.exports as unknown as OrthelWasmExports;
    const abi = exports.orthel_abi_version();
    if (abi !== OTHL_VERSION) {
      throw new OrthelError(
        "ABI_MISMATCH",
        `orthel: WASM ABI version mismatch (expected ${OTHL_VERSION}, got ${abi})`,
      );
    }
    this.#exports = exports;
  }

  /**
   * Internal zero-copy helper: executes `orthel_layout` and passes a live linear-memory
   * view of the response buffer to `consume` before freeing the input buffer.
   */
  #runWithResponseView<T>(requestBytes: Uint8Array, consume: (view: Uint8Array) => T): T {
    const ptr = this.#exports.orthel_alloc(requestBytes.byteLength);
    if (ptr === 0 && requestBytes.byteLength > 0) {
      throw new OrthelError(
        "LAYOUT_VALIDATION_ERROR",
        "orthel: WASM linear memory allocation failed (out of memory)",
      );
    }
    try {
      const mem = new Uint8Array(this.#exports.memory.buffer, ptr, requestBytes.byteLength);
      mem.set(requestBytes);
      const status = this.#exports.orthel_layout(ptr, requestBytes.byteLength);
      if (status === WASM_STATUS.ABI_ERROR) {
        throw new OrthelError("ABI_DECODE_ERROR", "orthel: ABI decoding failed in WASM module");
      }
      if (status !== WASM_STATUS.OK) {
        throw new OrthelError(
          "LAYOUT_VALIDATION_ERROR",
          `orthel: graph validation or layout failed (status ${status})`,
        );
      }

      const resPtr = this.#exports.orthel_result_ptr();
      const resLen = this.#exports.orthel_result_len();
      const view = new Uint8Array(this.#exports.memory.buffer, resPtr, resLen);
      return consume(view);
    } finally {
      this.#exports.orthel_dealloc(ptr, requestBytes.byteLength);
    }
  }

  /**
   * Execute layout directly on raw `OTHL` v1 binary request bytes and return a
   * standalone copied `OTHL` v1 response `Uint8Array` (ideal for zero-copy
   * `Transferable ArrayBuffer` Web Worker bridges).
   */
  layoutRaw(requestBytes: Uint8Array): Uint8Array {
    return this.#runWithResponseView(requestBytes, (view) => view.slice());
  }

  /**
   * Run orthogonal layered layout synchronously via zero-JSON TypedArray transfer.
   */
  layout(graph: OrthelGraph, options: OrthelOptions = {}): OrthelResult {
    const req = encodeRequest(graph, options);
    return this.#runWithResponseView(req, decodeResponse);
  }

  /**
   * Run layout and decode directly from WASM linear memory into dense TypedArrays
   * (`OrthelResultView`) with zero intermediate buffer copy and zero per-point JS
   * object allocations — ideal for high-FPS Canvas2D / WebGL / WebGPU renderers.
   */
  layoutView(graph: OrthelGraph, options: OrthelOptions = {}): OrthelResultView {
    const req = encodeRequest(graph, options);
    return this.#runWithResponseView(req, decodeResponseView);
  }
}

/**
 * Instantiate `orthel.wasm` from a `Response` (streaming), `ArrayBuffer`/`Uint8Array`,
 * or pre-compiled `WebAssembly.Module`.
 */
export async function initOrthel(source: WasmSource): Promise<OrthelEngine> {
  if (source instanceof WebAssembly.Module) {
    const instance = await WebAssembly.instantiate(source);
    return new OrthelEngine(instance);
  }

  if (source instanceof Response || source instanceof Promise) {
    const resp = await source;
    if (typeof WebAssembly.instantiateStreaming === "function") {
      const fallbackResp = typeof resp.clone === "function" ? resp.clone() : null;
      try {
        const { instance } = await WebAssembly.instantiateStreaming(resp);
        return new OrthelEngine(instance);
      } catch (err) {
        if (!fallbackResp) throw err;
        const bytes = await fallbackResp.arrayBuffer();
        const { instance } = await WebAssembly.instantiate(bytes);
        return new OrthelEngine(instance);
      }
    }
    const bytes = await resp.arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes);
    return new OrthelEngine(instance);
  }

  const { instance } = await WebAssembly.instantiate(source);
  return new OrthelEngine(instance);
}

/**
 * Extract a compact `PreviousLayout` snapshot from a prior `OrthelResult` to pass
 * into the next incremental layout call for Mental-Map preservation.
 */
export function toPreviousLayout(result: OrthelResult): PreviousLayout {
  return {
    nodes: result.nodes.map((n) => ({
      nodeId: n.id,
      x: n.x,
      y: n.y,
      layer: n.layer,
      order: n.order,
    })),
  };
}
