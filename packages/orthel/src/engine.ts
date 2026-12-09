import { decodeResponse, decodeResponseView, encodeRequest } from "./codec.js";
import { OrthelError, type OrthelErrorDetail } from "./errors.js";
import { OTHL_VERSION, WASM_ERROR_DETAIL, WASM_STATUS } from "./protocol.js";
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
  orthel_last_error_code?: () => number;
  orthel_last_error_param0?: () => number;
  orthel_last_error_param1?: () => number;
}

function formatWasmErrorDetail(
  code: number,
  p0: number,
  p1: number,
): { message: string; detail: OrthelErrorDetail } {
  switch (code) {
    case WASM_ERROR_DETAIL.ABI_NULL_OR_EMPTY:
      return {
        message: "orthel: empty or null OTHL request buffer",
        detail: { kind: "ABI_NULL_OR_EMPTY", code },
      };
    case WASM_ERROR_DETAIL.ABI_UNEXPECTED_EOF:
      return {
        message: "orthel: truncated OTHL binary request buffer",
        detail: { kind: "ABI_UNEXPECTED_EOF", code },
      };
    case WASM_ERROR_DETAIL.ABI_INVALID_MAGIC:
      return {
        message: "orthel: invalid OTHL magic header",
        detail: { kind: "ABI_INVALID_MAGIC", code },
      };
    case WASM_ERROR_DETAIL.ABI_UNSUPPORTED_VERSION:
      return {
        message: `orthel: unsupported OTHL ABI version ${p0}`,
        detail: { kind: "ABI_UNSUPPORTED_VERSION", code, targetId: p0 },
      };
    case WASM_ERROR_DETAIL.ABI_INVALID_DISCRIMINANT:
      return {
        message: "orthel: invalid enum discriminant in OTHL request",
        detail: { kind: "ABI_INVALID_DISCRIMINANT", code },
      };
    case WASM_ERROR_DETAIL.INVALID_NODE_DIMENSIONS:
      return {
        message: `orthel: node ${p0} has negative or non-finite dimensions`,
        detail: { kind: "INVALID_NODE_DIMENSIONS", code, index: p0 },
      };
    case WASM_ERROR_DETAIL.INVALID_PORT_OWNER:
      return {
        message: `orthel: port ${p0} references unknown node ${p1}`,
        detail: { kind: "INVALID_PORT_OWNER", code, index: p0, targetId: p1 },
      };
    case WASM_ERROR_DETAIL.INVALID_PORT_OFFSET:
      return {
        message: `orthel: port ${p0} has non-finite or out-of-range offset`,
        detail: { kind: "INVALID_PORT_OFFSET", code, index: p0 },
      };
    case WASM_ERROR_DETAIL.INVALID_EDGE_ENDPOINT:
      return {
        message: `orthel: edge ${p0} references unknown node ${p1}`,
        detail: { kind: "INVALID_EDGE_ENDPOINT", code, index: p0, targetId: p1 },
      };
    case WASM_ERROR_DETAIL.INVALID_EDGE_PORT:
      return {
        message: `orthel: edge ${p0} references invalid port ${p1}`,
        detail: { kind: "INVALID_EDGE_PORT", code, index: p0, targetId: p1 },
      };
    case WASM_ERROR_DETAIL.INVALID_EDGE_LABEL:
      return {
        message: `orthel: edge ${p0} has negative or non-finite label dimensions`,
        detail: { kind: "INVALID_EDGE_LABEL", code, index: p0 },
      };
    case WASM_ERROR_DETAIL.INVALID_GROUP_HIERARCHY:
      return {
        message: `orthel: group ${p0} is part of a cyclic parent hierarchy`,
        detail: { kind: "INVALID_GROUP_HIERARCHY", code, targetId: p0 },
      };
    case WASM_ERROR_DETAIL.INVALID_OPTIONS:
      return {
        message: "orthel: layout options contain invalid or out-of-range parameters",
        detail: { kind: "INVALID_OPTIONS", code },
      };
    default:
      return {
        message: `orthel: WASM error code ${code} (${p0}, ${p1})`,
        detail: { kind: "UNKNOWN", code, index: p0, targetId: p1 },
      };
  }
}

export type WasmSource = BufferSource | Response | Promise<Response> | WebAssembly.Module;

/**
 * Reusable synchronous handle to an instantiated `orthel.wasm` module.
 * Reuse the initialized module across layout requests.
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
      if (status !== WASM_STATUS.OK) {
        const errCode = this.#exports.orthel_last_error_code?.() ?? WASM_ERROR_DETAIL.NONE;
        if (errCode !== WASM_ERROR_DETAIL.NONE) {
          const p0 = this.#exports.orthel_last_error_param0?.() ?? 0;
          const p1 = this.#exports.orthel_last_error_param1?.() ?? 0;
          const formatted = formatWasmErrorDetail(errCode, p0, p1);
          const kindCode =
            status === WASM_STATUS.ABI_ERROR ? "ABI_DECODE_ERROR" : "LAYOUT_VALIDATION_ERROR";
          throw new OrthelError(kindCode, formatted.message, formatted.detail);
        }
        if (status === WASM_STATUS.ABI_ERROR) {
          throw new OrthelError("ABI_DECODE_ERROR", "orthel: ABI decoding failed in WASM module");
        }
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
 * a pre-compiled `WebAssembly.Module`, or automatically from the bundled `orthel.wasm`
 * adjacent to this package when `source` is omitted.
 */
export async function initOrthel(source?: WasmSource): Promise<OrthelEngine> {
  if (source === undefined) {
    const wasmUrl = new URL("../wasm/orthel.wasm", import.meta.url);
    if (wasmUrl.protocol === "file:") {
      const fsSpec = "node:fs/promises";
      const { readFile } = (await import(/* @vite-ignore */ fsSpec)) as {
        readFile(u: URL): Promise<Uint8Array>;
      };
      const bytes = await readFile(wasmUrl);
      const buffer = bytes.buffer.slice(
        bytes.byteOffset,
        bytes.byteOffset + bytes.byteLength,
      ) as ArrayBuffer;
      const { instance } = await WebAssembly.instantiate(buffer);
      return new OrthelEngine(instance);
    }
    return initOrthel(fetch(wasmUrl));
  }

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
