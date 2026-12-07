import { decodeResponse, encodeRequest } from "./codec.js";
import { OrthelError, type OrthelErrorCode } from "./errors.js";
import type { OrthelEngine } from "./engine.js";
import type { AsyncLayoutRunner, OrthelGraph, OrthelOptions, OrthelResult } from "./types.js";

/** Minimal structural subset shared by Web `Worker`, `MessagePort`, and `DedicatedWorkerGlobalScope`. */
export interface TransferableEndpoint {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  addEventListener(type: "message", listener: (event: { data: unknown }) => void): void;
  removeEventListener?(type: "message", listener: (event: { data: unknown }) => void): void;
}

interface WorkerRequestMessage {
  id: number;
  buffer: ArrayBuffer;
}

type WorkerResponseMessage =
  | { id: number; ok: true; buffer: ArrayBuffer }
  | { id: number; ok: false; code: OrthelErrorCode; message: string };

/**
 * Worker-side handler: receives raw `OTHL` v1 request `ArrayBuffer`s, runs
 * `engine.layoutRaw()`, and transfers the raw `OTHL` v1 response `ArrayBuffer`
 * back with zero JSON overhead and zero extra copies.
 */
export function attachOrthelWorker(
  engine: OrthelEngine,
  endpoint: TransferableEndpoint,
): () => void {
  const onMessage = (event: { data: unknown }): void => {
    const msg = event.data as WorkerRequestMessage | undefined;
    if (!msg || typeof msg.id !== "number" || !(msg.buffer instanceof ArrayBuffer)) {
      return;
    }

    try {
      const responseBytes = engine.layoutRaw(new Uint8Array(msg.buffer));
      const outBuf = responseBytes.buffer as ArrayBuffer;
      const reply: WorkerResponseMessage = { id: msg.id, ok: true, buffer: outBuf };
      endpoint.postMessage(reply, [outBuf]);
    } catch (err) {
      const code: OrthelErrorCode =
        err instanceof OrthelError ? err.code : "LAYOUT_VALIDATION_ERROR";
      const message = err instanceof Error ? err.message : String(err);
      const reply: WorkerResponseMessage = { id: msg.id, ok: false, code, message };
      endpoint.postMessage(reply);
    }
  };

  endpoint.addEventListener("message", onMessage);
  return () => {
    endpoint.removeEventListener?.("message", onMessage);
  };
}

/**
 * Main-thread client implementing [`AsyncLayoutRunner`] over a Web Worker or `MessagePort`
 * using zero-copy `Transferable ArrayBuffer` payloads.
 */
export class OrthelWorkerClient implements AsyncLayoutRunner {
  readonly #endpoint: TransferableEndpoint;
  readonly #pending = new Map<
    number,
    { resolve: (res: OrthelResult) => void; reject: (err: Error) => void }
  >();
  readonly #onMessage: (event: { data: unknown }) => void;
  #nextId = 1;

  constructor(endpoint: TransferableEndpoint) {
    this.#endpoint = endpoint;
    this.#onMessage = (event: { data: unknown }) => {
      const msg = event.data as WorkerResponseMessage | undefined;
      if (!msg || typeof msg.id !== "number") return;
      const entry = this.#pending.get(msg.id);
      if (!entry) return;
      this.#pending.delete(msg.id);

      if (!msg.ok) {
        entry.reject(new OrthelError(msg.code, msg.message));
        return;
      }
      try {
        entry.resolve(decodeResponse(new Uint8Array(msg.buffer)));
      } catch (err) {
        entry.reject(err instanceof Error ? err : new Error(String(err)));
      }
    };
    this.#endpoint.addEventListener("message", this.#onMessage);
  }

  layout(graph: OrthelGraph, options: OrthelOptions = {}): Promise<OrthelResult> {
    const id = this.#nextId++;
    const reqBytes = encodeRequest(graph, options);
    const reqBuf = reqBytes.buffer as ArrayBuffer;

    return new Promise<OrthelResult>((resolve, reject) => {
      this.#pending.set(id, { resolve, reject });
      const payload: WorkerRequestMessage = { id, buffer: reqBuf };
      this.#endpoint.postMessage(payload, [reqBuf]);
    });
  }

  dispose(): void {
    this.#endpoint.removeEventListener?.("message", this.#onMessage);
    for (const [, pending] of this.#pending) {
      pending.reject(new Error("orthel: worker client disposed before layout completed"));
    }
    this.#pending.clear();
  }
}
