import { decodeResponse, encodeRequest } from "./codec.js";
import { OrthelError, type OrthelErrorCode } from "./errors.js";
import type { OrthelEngine } from "./engine.js";
import type { AsyncLayoutRunner, OrthelGraph, OrthelOptions, OrthelResult } from "./types.js";

/** Minimal structural subset shared by Web `Worker`, `MessagePort`, and `DedicatedWorkerGlobalScope`. */
export interface TransferableEndpoint {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  addEventListener(type: string, listener: (event: { data: unknown }) => void): void;
  removeEventListener?(type: string, listener: (event: { data: unknown }) => void): void;
}

interface WorkerRequestMessage {
  id: number;
  buffer: ArrayBuffer;
}

type WorkerControlMessage = { type: "orthel:ready" } | { type: "orthel:ping" };

type WorkerResponseMessage =
  | { id: number; ok: true; buffer: ArrayBuffer }
  | { id: number; ok: false; code: OrthelErrorCode; message: string }
  | WorkerControlMessage;

/**
 * Worker-side handler: receives raw `OTHL` v1 request `ArrayBuffer`s, runs
 * `engine.layoutRaw()`, and transfers the raw `OTHL` v1 response `ArrayBuffer`
 * back with zero JSON overhead. Emits `{ type: "orthel:ready" }` so clients
 * created before worker startup buffer requests safely without losing messages.
 */
export function attachOrthelWorker(
  engine: OrthelEngine,
  endpoint: TransferableEndpoint,
): () => void {
  const onMessage = (event: { data: unknown }): void => {
    const raw = event.data as Partial<WorkerRequestMessage & WorkerControlMessage> | undefined;
    if (!raw || typeof raw !== "object") {
      return;
    }
    if (raw.type === "orthel:ping") {
      endpoint.postMessage({ type: "orthel:ready" } satisfies WorkerControlMessage);
      return;
    }
    if (typeof raw.id !== "number" || !(raw.buffer instanceof ArrayBuffer)) {
      return;
    }

    try {
      const responseBytes = engine.layoutRaw(new Uint8Array(raw.buffer));
      const outBuf = responseBytes.buffer as ArrayBuffer;
      const reply: WorkerResponseMessage = { id: raw.id, ok: true, buffer: outBuf };
      endpoint.postMessage(reply, [outBuf]);
    } catch (err) {
      const code: OrthelErrorCode =
        err instanceof OrthelError ? err.code : "LAYOUT_VALIDATION_ERROR";
      const message = err instanceof Error ? err.message : String(err);
      const reply: WorkerResponseMessage = { id: raw.id, ok: false, code, message };
      endpoint.postMessage(reply);
    }
  };

  endpoint.addEventListener("message", onMessage);
  endpoint.postMessage({ type: "orthel:ready" } satisfies WorkerControlMessage);
  return () => {
    endpoint.removeEventListener?.("message", onMessage);
  };
}

export interface OrthelWorkerClientOptions {
  /** Optional request timeout in milliseconds (rejects pending requests on expiry). */
  timeoutMs?: number;
}

/**
 * Main-thread client implementing [`AsyncLayoutRunner`] over a Web Worker or `MessagePort`
 * using Transferable `ArrayBuffer` payloads with ready-handshake buffering and optional timeout.
 */
export class OrthelWorkerClient implements AsyncLayoutRunner {
  readonly #endpoint: TransferableEndpoint;
  readonly #timeoutMs: number | undefined;
  readonly #pending = new Map<
    number,
    {
      resolve: (res: OrthelResult) => void;
      reject: (err: Error) => void;
      timer?: ReturnType<typeof setTimeout>;
    }
  >();
  readonly #outbox: WorkerRequestMessage[] = [];
  readonly #onMessage: (event: { data: unknown }) => void;
  readonly #onError: (event: unknown) => void;
  #nextId = 1;
  #ready = false;
  #disposed = false;

  constructor(endpoint: TransferableEndpoint, options: OrthelWorkerClientOptions = {}) {
    this.#endpoint = endpoint;
    this.#timeoutMs = options.timeoutMs;
    this.#onMessage = (event: { data: unknown }) => {
      const msg = event.data as WorkerResponseMessage | undefined;
      if (!msg || typeof msg !== "object") return;
      if ("type" in msg && msg.type === "orthel:ready") {
        if (!this.#ready) {
          this.#ready = true;
          this.#flushOutbox();
        }
        return;
      }
      if (!("id" in msg) || typeof msg.id !== "number") return;
      const entry = this.#pending.get(msg.id);
      if (!entry) return;
      if (entry.timer !== undefined) clearTimeout(entry.timer);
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
    this.#onError = (event: unknown) => {
      const detail =
        event && typeof event === "object" && "message" in event && typeof event.message === "string"
          ? event.message
          : "worker crashed or encountered a message error";
      const err = new OrthelError("LAYOUT_VALIDATION_ERROR", `orthel: ${detail}`);
      for (const [, pending] of this.#pending) {
        if (pending.timer !== undefined) clearTimeout(pending.timer);
        pending.reject(err);
      }
      this.#pending.clear();
      this.#outbox.length = 0;
    };
    this.#endpoint.addEventListener("message", this.#onMessage);
    this.#endpoint.addEventListener?.("error", this.#onError);
    this.#endpoint.addEventListener?.("messageerror", this.#onError);
    try {
      this.#endpoint.postMessage({ type: "orthel:ping" } satisfies WorkerControlMessage);
    } catch {
      // Ignore if endpoint is not yet accepting messages; worker will emit orthel:ready.
    }
  }

  #flushOutbox(): void {
    while (this.#outbox.length > 0 && !this.#disposed) {
      const payload = this.#outbox.shift()!;
      try {
        this.#endpoint.postMessage(payload, [payload.buffer]);
      } catch (err) {
        const entry = this.#pending.get(payload.id);
        if (entry) {
          if (entry.timer !== undefined) clearTimeout(entry.timer);
          this.#pending.delete(payload.id);
          entry.reject(err instanceof Error ? err : new Error(String(err)));
        }
      }
    }
  }

  layout(graph: OrthelGraph, options: OrthelOptions = {}): Promise<OrthelResult> {
    if (this.#disposed) {
      return Promise.reject(new Error("orthel: worker client has been disposed"));
    }
    const id = this.#nextId++;
    const reqBytes = encodeRequest(graph, options);
    const reqBuf = reqBytes.buffer as ArrayBuffer;

    return new Promise<OrthelResult>((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout> | undefined;
      if (this.#timeoutMs !== undefined && this.#timeoutMs > 0) {
        timer = setTimeout(() => {
          const entry = this.#pending.get(id);
          if (entry) {
            this.#pending.delete(id);
            reject(
              new OrthelError(
                "LAYOUT_VALIDATION_ERROR",
                `orthel: worker layout timed out after ${this.#timeoutMs}ms`,
              ),
            );
          }
        }, this.#timeoutMs);
      }
      this.#pending.set(id, { resolve, reject, ...(timer !== undefined ? { timer } : {}) });
      const payload: WorkerRequestMessage = { id, buffer: reqBuf };
      if (!this.#ready) {
        this.#outbox.push(payload);
        return;
      }
      try {
        this.#endpoint.postMessage(payload, [reqBuf]);
      } catch (err) {
        if (timer !== undefined) clearTimeout(timer);
        this.#pending.delete(id);
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    });
  }

  dispose(): void {
    this.#disposed = true;
    this.#endpoint.removeEventListener?.("message", this.#onMessage);
    this.#endpoint.removeEventListener?.("error", this.#onError);
    this.#endpoint.removeEventListener?.("messageerror", this.#onError);
    this.#outbox.length = 0;
    for (const [, pending] of this.#pending) {
      if (pending.timer !== undefined) clearTimeout(pending.timer);
      pending.reject(new Error("orthel: worker client disposed before layout completed"));
    }
    this.#pending.clear();
  }
}
