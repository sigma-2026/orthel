<p align="center">
  <img src="./assets/hero-banner.svg" alt="orthel — 洁净室、MIT/Apache-2.0、小于 100KB WASM 的正交分层布局引擎" width="100%" />
</p>

<p align="center">
  <strong>100% Clean-Room &middot; MIT / Apache-2.0 &middot; &lt; 100KB WASM &middot; 零 EPL/GPL 法务阻力</strong>
</p>

<p align="center">
  <a href="./README.md">English</a> &middot;
  <a href="./CLEAN_ROOM.md">Clean-Room 工程规范</a> &middot;
  <a href="./docs/ARCHITECTURE.md">技术架构</a> &middot;
  <a href="./docs/BENCHMARKS.md">基准测试方法论</a> &middot;
  <a href="./docs/ROADMAP.md">路线图</a>
</p>

## 为什么我们没有移植 ELK？

把 Java ELK 1:1 机械移植到 Rust，会得到一个 **5.4 MB 的 WASM 巨兽** 和传染性的 **EPL-2.0 / GPL-3.0+ 协议**。

**`orthel`** 是一个 **100% 洁净室（Clean-Room）、MIT / Apache-2.0 双许可、未压缩小于 100 KB 的 Rust/WASM 正交分层布局内核** —— 专为现代 Web 画布（React Flow、Vue Flow、AI Agent 工作流编排、低代码画布）与商业 Rust 原生应用打造。

<p align="center">
  <img src="./assets/bundle-comparison.svg" alt="Web 端未压缩包体对比" width="100%" />
</p>

## 选型对照：什么时候该用 `orthel`，什么时候不该用？

我们坦诚明确适用边界：

- **请直接使用 `@openedges/elk-layout`**：如果你在 **Node.js 服务端跑批（NAPI）**、需要 Eclipse ELK 的全部 12+ 种算法，或必须与 Java ELK 保持 100% 像素零漂移对齐。
- **请选择 `orthel`**：如果你在做 **浏览器端交互画布**、无法接受 5.4 MB WASM 拖垮首屏冷启动、需要 **纯 MIT / Apache-2.0 协议**避开法务审查，或需要面向 **React Flow / AI 流式工作流** 的低抖动增量稳定布局（Mental-Map Preservation）。

| 对比维度 | `dagre` | `elkjs` | `@openedges/elk-layout` (WASM) | `orthel` |
|---|---|---|---|---|
| **核心定位** | 极简纯 JS DAG | Java ELK 的 GWT 转译 | Java ELK 1:1 全量 Rust 移植 | 浏览器优先的现代正交分层内核 |
| **未压缩体积** | ~40–60 KB | ~1.4 MB | 5.4 MB | **< 100 KB**（gzip < 40 KB） |
| **开源协议** | MIT | EPL-2.0 | EPL-2.0 / 条件 GPL-3.0+ | **Clean-Room MIT / Apache-2.0** |
| **固定端口 + 90° 正交布线** | 不支持 / 极弱 | 强 | 强（1:1 复刻） | **核心一等公民（原生内置）** |
| **Web 首屏冷启动** | 极快 | 慢（GWT 初始化） | 慢（5.4 MB 下载 + 编译） | **毫秒级实例化** |
| **增量稳定性（Mental Map）** | 无 | 无 | 无（受限于 1:1 兼容） | **原生内置低抖动更新** |
| **最适场景** | 极简流程图 | 历史遗留前端 | Node.js 服务端 NAPI / 严格 ELK 迁移 | **React Flow / AI 工作流 / Web 与商业 Rust** |

## 核心设计特点

1. **小于 100 KB 的 Web-First 体量**：聚焦 80% 开发者真正需要的分层布局 + 固定端口 + 90° 正交通道布线 + 轻量分组；彻底抛弃 `serde_json`、`wasm-bindgen` 胶水与 Java 反射元数据，通过扁平小端序 `OTHL` v1 `TypedArray` 二进制协议跨界传输。
2. **全端通用**：默认 WASM 产物不强依赖 `simd128` 与 Reference Types，开箱即用兼容主流浏览器、Web Workers、企业内网 WebView、Cloudflare Workers（免费版 3 MB 限制内游刃有余）、Deno、Bun 与 Node.js。
3. **心智地图增量稳定性（Mental-Map Preservation）**：在用户拖拽节点或 AI Agent 流式生成新节点时，通过 `previousLayout` 锚定历史相对序，显著降低全图重排抖动。
4. **零依赖纯 Rust 内核**：`orthel-core` 启用 `#![forbid(unsafe_code)]`，支持 `no_std + alloc` 且**零第三方 crate 依赖**，可被 Typst、Dioxus、egui、Tauri 商业软件安全静态链接。

## 本地构建与验证

```bash
# 运行 Rust 单元测试与几何不变量集成测试
cargo test --workspace

# 验证 orthel-core 与 orthel-abi 的 no_std 兼容性
cargo check -p orthel-core --no-default-features
cargo check -p orthel-abi --no-default-features

# 构建 WASM 并自动执行 <100KB 未压缩 / <40KB gzip 体积门禁
bash scripts/build-wasm.sh

# 运行许可证合规门禁（禁止任何 EPL/GPL/AGPL 依赖）
cargo deny check licenses

# 运行 TypeScript 二进制协议测试
node --test packages/orthel/test/*.test.mjs
```

## 洁净室原则与开源许可

本项目严格遵循 [`CLEAN_ROOM.md`](./CLEAN_ROOM.md) 洁净室工程政策：严禁参考、复制、翻译 Eclipse ELK、`elkjs`、`openedges/elk-rs` 或任何 EPL/GPL 许可的布局引擎源码（包括 AI 辅助编程场景下的提示词污染防控）。

本项目采用 **MIT** 或 **Apache-2.0** 双重开源许可，用户可任选其一使用。
