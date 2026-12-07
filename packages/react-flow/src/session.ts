import {
  toPreviousLayout,
  type AsyncLayoutRunner,
  type LayoutRunner,
  type PreviousLayout,
} from "orthel";
import { applyFlowResult, buildFlowGraph } from "./adapter.js";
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
  readonly #idRegistry = new StableIdRegistry();
  #lastSnapshot: PreviousLayout | undefined;

  constructor(runner: LayoutRunner) {
    this.#runner = runner;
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
    const translation = buildFlowGraph(
      flowNodes,
      flowEdges,
      this.#idRegistry,
      this.#lastSnapshot,
      options,
    );

    const result = this.#runner.layout(translation.graph, options);
    const snapshot = toPreviousLayout(result);
    this.#lastSnapshot = snapshot;

    const { nodes, edges } = applyFlowResult(flowNodes, flowEdges, result, translation, options);
    return { nodes, edges, result, snapshot };
  }
}

/**
 * Asynchronous incremental layout controller backed by an [`AsyncLayoutRunner`]
 * (e.g., `OrthelWorkerClient`) for zero-jank off-main-thread canvas layouts.
 */
export class AsyncFlowLayoutSession {
  readonly #runner: AsyncLayoutRunner;
  readonly #idRegistry = new StableIdRegistry();
  #lastSnapshot: PreviousLayout | undefined;

  constructor(runner: AsyncLayoutRunner) {
    this.#runner = runner;
  }

  reset(): void {
    this.#lastSnapshot = undefined;
  }

  resetAll(): void {
    this.#lastSnapshot = undefined;
    this.#idRegistry.clear();
  }

  async layout<N extends FlowNodeLike, E extends FlowEdgeLike>(
    flowNodes: readonly N[],
    flowEdges: readonly E[],
    options: FlowLayoutOptions = {},
  ): Promise<FlowLayoutOutput<N, E>> {
    const translation = buildFlowGraph(
      flowNodes,
      flowEdges,
      this.#idRegistry,
      this.#lastSnapshot,
      options,
    );

    const result = await this.#runner.layout(translation.graph, options);
    const snapshot = toPreviousLayout(result);
    this.#lastSnapshot = snapshot;

    const { nodes, edges } = applyFlowResult(flowNodes, flowEdges, result, translation, options);
    return { nodes, edges, result, snapshot };
  }
}
