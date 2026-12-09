import {
  toPreviousLayout,
  type AsyncLayoutRunner,
  type LayoutRunner,
  type PreviousLayout,
} from "orthel";
import { applyFlowResult, buildFlowGraph, toOrthelOptions } from "./adapter.js";
import { StableIdRegistry } from "./id-registry.js";
import type {
  FlowEdgeLike,
  FlowLayoutOptions,
  FlowLayoutOutput,
  FlowNodeLike,
} from "./types.js";

/**
 * Stateful synchronous incremental layout controller for React Flow / Vue Flow canvases.
 * Automatically tracks string-to-numeric IDs and feeds `PreviousLayout` into
 * subsequent layout passes so adding/streaming nodes causes minimal visual churn.
 */
export class FlowLayoutSession {
  readonly #runner: LayoutRunner;
  readonly #defaultOptions: FlowLayoutOptions;
  readonly #idRegistry = new StableIdRegistry();
  #lastSnapshot: PreviousLayout | undefined;

  constructor(runner: LayoutRunner, defaultOptions: FlowLayoutOptions = {}) {
    this.#runner = runner;
    this.#defaultOptions = defaultOptions;
  }

  /** Reset stored Mental-Map history (e.g., when loading a brand-new document). */
  reset(): void {
    this.#lastSnapshot = undefined;
  }

  /** Reset both Mental-Map history and tracked string-to-numeric ID assignments. */
  resetAll(): void {
    this.#lastSnapshot = undefined;
    this.#idRegistry.clear();
  }

  /** Run incremental layout and update internal Mental-Map history. */
  layout<N extends FlowNodeLike, E extends FlowEdgeLike>(
    flowNodes: readonly N[],
    flowEdges: readonly E[],
    options: FlowLayoutOptions = {},
  ): FlowLayoutOutput<N, E> {
    const merged: FlowLayoutOptions = { ...this.#defaultOptions, ...options };
    const translation = buildFlowGraph(
      flowNodes,
      flowEdges,
      this.#idRegistry,
      this.#lastSnapshot,
      merged,
    );

    const result = this.#runner.layout(translation.graph, toOrthelOptions(merged));
    const snapshot = toPreviousLayout(result);
    this.#lastSnapshot = snapshot;

    const { nodes, edges } = applyFlowResult(flowNodes, flowEdges, result, translation, merged);
    return { nodes, edges, result, snapshot };
  }
}

/**
 * Asynchronous incremental layout controller backed by an [`AsyncLayoutRunner`]
 * (e.g., `OrthelWorkerClient`) for zero-jank off-main-thread canvas layouts.
 */
export class AsyncFlowLayoutSession {
  readonly #runner: AsyncLayoutRunner;
  readonly #defaultOptions: FlowLayoutOptions;
  readonly #idRegistry = new StableIdRegistry();
  #lastSnapshot: PreviousLayout | undefined;
  #lastOutput: FlowLayoutOutput<FlowNodeLike, FlowEdgeLike> | undefined;
  #requestSeq = 0;
  #epoch = 0;
  #latestAppliedSeq = 0;

  constructor(runner: AsyncLayoutRunner, defaultOptions: FlowLayoutOptions = {}) {
    this.#runner = runner;
    this.#defaultOptions = defaultOptions;
  }

  reset(): void {
    this.#lastSnapshot = undefined;
    this.#lastOutput = undefined;
    this.#epoch++;
    this.#latestAppliedSeq = ++this.#requestSeq;
  }

  resetAll(): void {
    this.#lastSnapshot = undefined;
    this.#lastOutput = undefined;
    this.#idRegistry.clear();
    this.#epoch++;
    this.#latestAppliedSeq = ++this.#requestSeq;
  }

  async layout<N extends FlowNodeLike, E extends FlowEdgeLike>(
    flowNodes: readonly N[],
    flowEdges: readonly E[],
    options: FlowLayoutOptions = {},
  ): Promise<FlowLayoutOutput<N, E>> {
    const epoch = this.#epoch;
    const seq = ++this.#requestSeq;
    const merged: FlowLayoutOptions = { ...this.#defaultOptions, ...options };
    const translation = buildFlowGraph(
      flowNodes,
      flowEdges,
      this.#idRegistry,
      this.#lastSnapshot,
      merged,
    );

    const result = await this.#runner.layout(translation.graph, toOrthelOptions(merged));
    if (epoch !== this.#epoch) {
      const error = new Error("Layout discarded: the canvas session was reset.");
      error.name = "AbortError";
      throw error;
    }
    if (seq < this.#latestAppliedSeq && this.#lastOutput) {
      return this.#lastOutput as FlowLayoutOutput<N, E>;
    }

    const snapshot = toPreviousLayout(result);
    this.#latestAppliedSeq = seq;
    this.#lastSnapshot = snapshot;

    const { nodes, edges } = applyFlowResult(flowNodes, flowEdges, result, translation, merged);
    const out: FlowLayoutOutput<N, E> = { nodes, edges, result, snapshot };
    this.#lastOutput = out as unknown as FlowLayoutOutput<FlowNodeLike, FlowEdgeLike>;
    return out;
  }
}
