# orthel

[English](README.md) · [在线试用](https://sigma-2026.github.io/orthel/) · [Bench 案例图册](https://sigma-2026.github.io/orthel-bench/) · [MIT 许可证](LICENSE) · **源码 Alpha：0.1.0-alpha.0**

orthel 是面向持续编辑工作流的正交布局引擎。拖动节点时，线跟随实际测量的端口，无关边可以保留原对象；Agent 给平面工作流追加分支时，已有步骤可以留在原地。内核可直接用于 Rust，也可通过 WASM 在浏览器中运行。

[![研究 Agent：规划步骤分派三个工具，再汇合到回答节点](assets/hero-banner.svg)](https://sigma-2026.github.io/orthel/)

| 画布动作 | 接口 | 行为与边界 |
|---|---|---|
| 打开图、主动整理 | `OrthelEngine.layout` / `FlowLayoutSession` | 计算节点位置与路线；可用历史坐标引导下一次布局。 |
| 拖动节点 | `FlowRoutingSession.route` | 保留未受影响的连线；端口完全遮挡时暂不画线，障碍移走后重试。 |
| Agent 追加分支 | `createFlowStream` | 支持的平面 DAG 追加固定旧节点。成环、嵌套组或替换几何信息时回到宿主的完整布局。 |

首页有 8 个可运行的工作流。打开默认的 **Research agent**，拖动一个工具，看有多少条路线保持原形；点 **Add node**，看有多少个旧节点留在原地。也可以试试并行检查汇合的[发布流水线](https://sigma-2026.github.io/orthel/?patch=release)，或带返工回路的[评审流程](https://sigma-2026.github.io/orthel/?patch=review)。下方的[实测图](https://sigma-2026.github.io/orthel/#field-notes)展示同一张 DAG 的宽度、交叉和折点如何变化。

## 从源码运行

准备 Node 22、pnpm 8.15.3、rustup，以及能运行 `wasm-opt --version` 的 Binaryen **134**。仓库固定 Rust 工具链；WASM 和 JS 由源码生成。

```sh
git clone https://github.com/sigma-2026/orthel.git
cd orthel
pnpm install --frozen-lockfile
pnpm build
pnpm build:site
python3 -m http.server 4173 --directory dist-site
```

打开 <http://localhost:4173>。接入自己的项目，请看[本地打包与安装](docs/RELEASE.md#rehearse-the-packages)或 [React Flow 端口和追加分支示例](packages/react-flow/README.md)。首次上架前可直接安装本地包；维护者可以在 GitHub Actions [演练或按版本标签发布 alpha](docs/RELEASE.md#registry-alpha-releases)。

## 实测结果

| 场景 | 结果 | 如何解读 |
|---|---:|---|
| 默认 WASM | 151.15 KiB raw / 67.74 KiB gzip | 预算 160 / 70 KiB；SIMD 是可选的独立构建。 |
| 局部拖动布线 | P95 3.4 ms | 桌面 Chromium、React Flow 13、1,024 节点和 1,984 条边，38 次更新；每次中位复用 1,980 条边。不含整帧呈现。 |
| 默认 DAG 折点 | 96 张减少，22 张持平 | 相比上一轮布局，118 张合成图的总折点减少 4.0%，交叉、占宽、线长逐图均无回退。 |
| 允许自由接线 | 总折点减少 13.9% | 只适合没有固定接线面的节点。改善完整布局的图面质量会增加计算时间。 |

![相同缩放下的真实布局对照，红色线是少拐弯的边](docs/bends-default-before-after.svg)

[折点实测与复测方法](docs/DAG-BENDS-2026-12-09.zh-CN.md) · [普通 DAG 与真实画布拖动](docs/DAG-AND-EDITING-2026-12-09.zh-CN.md) · [独立验证仓库](https://github.com/sigma-2026/orthel-bench)

普通 DAG 的精修路径针对每个连通分量不超过 160 个真实节点、240 条边；大图和带约束的图仍可走基础布局。当前是适合团队灰度的 Alpha，尚无真实客户长会话或全浏览器性能承诺。[灰度与回退建议](docs/RELEASE.md#production-trial)。

## 文档入口

| 想做什么 | 去哪里 |
|---|---|
| 理解 Rust 内核、WASM 与二进制协议 | [架构](docs/ARCHITECTURE.md) · [SDK](packages/orthel/README.md) |
| 接入编辑器、Worker，或迁移已有图 | [React Flow 迁移](docs/MIGRATION_REACT_FLOW.md) · [ELK JSON 兼容子集](packages/elk-compat/README.md) |
| 参与开发或报告问题 | [贡献指南](CONTRIBUTING.md) · [洁净室规则](CLEAN_ROOM.md) · [安全报告](SECURITY.md) |

Rust 核心和 ABI 无第三方 crate 依赖，支持 `no_std + alloc`。本项目代码采用 [MIT 许可证](LICENSE)。
