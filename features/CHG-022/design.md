Change: CHG-022
Version: v0.1
Spec-Hash: cec44644012abe65c5be23c5f4f76cd42385c0506a582dcb41ce9de70bc5bf0e

# CHG-022 · Design

## 实现方案

仓库 `ice-translator`，分支 `main`（按 `codebase/repositories.json` 登记）；修复代码已随 commit `eda5631`（待批队列 233，2026-12-07 14:15）落地，本包 2026-12-08 后补规格，**代码净增量 0**，全部改动集中在一个文件的判定出处：`crates/ice-app/src/system/selection.rs`。行号取 2026-12-08 现查（HEAD `0a67c2f`）。

**核心区分（全包的命门）**：D-59 不是"单击阈值定得不准"，而是**同一件事在两处各写了一套判据**。框选那一支（`settle_tap`）从 2026-11-23 起就按"块尺寸为主、时长为辅"收敛了（`CLICK_TAP_MAX_PT=24` `:76`、`CLICK_TAP_MAX_SEC=0.25` `:83`、`CLICK_TAP_FLICK_PT=120` `:86`）；取窗那一支却在调用点自己硬编码一句"按住 < 0.5 秒"，**根本不问手上下拖出来的块有多大**（`git show eda5631` 的减行：`saved_window.is_some_and(|wr| held < 0.5 && wr.expand(48.0).contains(here));`）。于是同一笔利落框选在两套判据下结论相反——框选说"拖拽"、取窗说"单击"——取窗赢，整扇窗被交出去。合一的修法是**让抬手只有一条问话**，而不是去调 0.5 这个数。

模块落点：

| 落点 | 干什么 | 为什么在这里 |
|---|---|---|
| `selection.rs:93` `counts_as_single_click(held_sec, side)` | 全模块唯一"算不算单击"判据：`side <= 24` 或（`held <= 0.25` 且 `side <= 120`） | 两条常数档历史（2026-11-23 两格真机反馈）原样收进一个函数；doc 注释点名"D-59 收口"，抬手还框与亮窗直选都问它 |
| `selection.rs:100-101` `window_take_on_release(held_sec, box_side, here, wr)` | 直选整窗的完整判据＝`counts_as_single_click(held_sec, box_side) && wr.expand(48.0).contains(here)` | **48 点容差在产出段唯一一处出处**（给"点在窗标题上、松手滑下一点"留余量）；单击部分不再自写，只问唯一判据 |
| `selection.rs:2636` | 抬手帧、`release()` 之后先量 `let box_side = next.rect.map_or(0.0, \|r\| r.width().max(r.height()))` | **取值时机是命门**：必须在 `settle_tap`（`:2662`）改动 `rect` 之前量。`settle_tap` 判成单击会把 `rect` 还回 `previous`——改完再量，拖出来的大块会被看成 0 点起笔抖动，判据当场作废且**行为测试照样绿**（红的是接线不是数字） |
| `selection.rs:2638` | `saved_window.is_some_and(\|wr\| window_take_on_release(held as f32, box_side, here, wr))` | 旧硬编码行的替换位：抬手时问的就是那个唯一函数，`box_side` 作参数报进去 |
| `selection.rs:371/:381` `settle_tap` | 抬手还框一支：`let tap = counts_as_single_click(held_sec, side)` | 与直选同一处判据——两条路不再各写一套数（spec REQ-301 的"同一笔判得一样"） |
| `selection.rs:6972` `a_deliberate_box_drag_is_never_taken_as_the_whole_window` | 行为判据：五组读数钉住三格——0.384/788.5 与 0.30/300 不许直选（含真机未复现的临界值）；0.10/6、0.90/20 仍直选；0.20/110 甩动仍直选、0.10/160 大块不许；离窗 48 点外不许；最后两格钉"两处问的是同一条" | 直选与还框共用判据后，行为面用它锁语义 |
| `selection.rs:7023` `the_window_take_asks_the_shared_click_criterion_at_release` | **接线核查**：用 `implementation_lines(include_str!("selection.rs"))` 读产出段（截掉 `#[cfg(test)]`、滤掉注释行），钉四件事——产出段无 `held < 0.5` 字面量、`expand(48.0)` 出现次数 = 1、`let box_side = next.rect.map_or(0.0` 在、调用形状行与 `let tap = counts_as_single_click(held_sec, side)` 在 | 行为测试测不出"判据函数没被调用"这一族回退；字面量核查把"合一"钉在源码形状上，写回旧路即红 |

**关键约束**：判据常数三档不动（改数＝改已批行为，走 revise）；48 点容差不挪出处不加第二处；"单击仍可取窗"不许改小；本包不动 `crates/`、`docs/` 与 CHG-021 文件。

## REQ-301 实现与验证

调用链（修后，抬手帧）：鼠标主键抬起 → `next.release(...)`（把没拖过的手势还原为旧框）→ **`:2636` 量 `box_side`** → `:2638` `window_take_on_release(held, box_side, here, wr)`——第一问 `counts_as_single_click`（唯一判据），第二问 48 点近窗 → 判成直选：丢掉小框、还回 `previous`、`take_window` + `MaskOut::Confirm` 交整窗；否则落入 `else` 分支 `:2662` `settle_tap(held)`——同一判据再问一次，决定还框还是留框。**两条路各处的 `tap` 结论来自同一函数同一组常数**，分叉在结构上不可能再出现。日志把输入一起打出来（`按下时亮窗抬手直选 … 按住=…秒 块=…点` / `window_click=false 按住=…秒 块=…点`），真机可对着读数复核判据没问错东西。

验证：V-001 行为判据第⑤组（同一笔在两条路里判得一样）；V-003 静态 grep 产出段 `held < 0.5` 归零；V-004 真机三格。

## REQ-302 实现与验证

"有意的框选"在唯一判据下就是"块超过抖动档且不满足快甩档"：`side > 24` 且（`held > 0.25` 或 `side > 120`）⇒ `counts_as_single_click` 为假 ⇒ `window_take_on_release` 为假——手下有亮窗也不直选，落入框选交付（`settle_tap` 同判 ⇒ `claim_box` 留框）。真机轮 0.594～1.022 秒、块 710.9～1277.5 点五笔全部走这一岔（`/tmp/ice-1207j.log` 第 82/83、85、87、107/108、128/129 行）。缺陷时代那笔 0.384 秒／788.5 点由 `:6978` 的断言钉住——**该值真机未复现，是判据的回归锁，不是用户证过的格子**（spec 事实 8 的诚实边界，V-004 note 同口径）。

验证：V-001 第①组断言；V-004 真机 W-6.12 第①格（0.594 秒以上读数覆盖）。

## REQ-303 实现与验证

单击三档原样保留：几乎没挪动（≤24 点，快慢都算——`0.90 秒／20 点` 仍直选是 2026-11-23 第一格的语义）、快甩档（≤0.25 秒且 ≤120 点，第二格）；近窗条件维持 48 点容差（`here` 落在 `wr.expand(48.0)` 内）。判成直选后 `next.rect = next.previous`、`take_window`、`MaskOut::Confirm{display, rect}` 交付路径不变——**本包只换了"问什么"，没换"赢了之后做什么"**，所以点击取窗功能没有被改小的空间可言；无头判据第②③④组把这四种读数各钉一格。

验证：V-001 第②③④组断言；V-004 真机 W-6.12 第②③格（0.013／0.117 秒两笔仍直选，12-07 14:08 已认）。

## REQ-304 实现与验证

字面量核查怎么防回退：`implementation_lines` 从 `#[cfg(test)]` 处截断并滤掉注释行，所以 `:7026` 里守卫自己写的 `"held < 0.5"` 字符串**不被计入**被检文本——产出段只要有人再手写时长判据（无论写成 `if held < 0.5` 还是三元式），`body.contains("held < 0.5")` 即真即红；`expand(48.0)` 计数钉 1 防第二处容差；`let box_side` 行与调用形状行防"参数漏报回退成只看时长"；`let tap = counts_as_single_click(held_sec, side)` 行防还框一支又自写一套。夹具注释里写明依赖"测试一律放文件末尾"的仓库纪律（`system/mod.rs:55-60`），搬回中间会让截断读法看不见后段真代码。

后补账边界：本包台账只新增 `features/CHG-022/`；`docs/06-test-cases.md:356`（W-6.12）与 `eda5631` 提交信息里的原话即现成出处，不回去改它们。敏感词与外泄口径照仓规（`./sdd scan` 的第三方品牌与过程措辞两条规则；CHG-021 V-002 栽过的"grep 命中守卫自己的字面量"这一课，已写进 V-003 的 note 与命令）；scan 门随 `approve/seal-plan` 内置跑过，不单列验证条目。

验证：V-002 接线核查（本 REQ 的前半）；V-003 独立静态 grep（防"核查夹具本身被改瞎"的第二人视角）。

## 影响与回滚

涉及仓库 `ice-translator`、文件 `crates/ice-app/src/system/selection.rs`（判据合一＋两处守卫判据，均已随 `eda5631` 落地，本包不再动）与 `docs/06-test-cases.md`（W-6.12 登记，同样已在 233 里）。兼容性：无配置、无数据迁移、无依赖变化；行为差异两处——**利落拖出大块不再交出整窗**（修的就是它）、**慢速但没拖出块的单击仍直选**（不改小的证明格）。回滚条件：真机单击取窗失效（W-6.12 第②格红，停止条件 3）或守卫判据红且确属盘上代码漂移（停止条件 1）。回滚方法：revert `eda5631` 中本包对应的减/加行（会连带 CHG-021 两件事，需按队列流程整笔评估，本包不拆）。

## 验证层次

本地无头两条：行为判据（五组读数三格语义）与接线核查（字面量＋形状），已各 1 passed；全仓 `cargo test --workspace` 927 passed / 0 failed / 7 ignored 不回退（2026-12-08 现跑）。静态一条：产出段 `held < 0.5` 归零的独立 grep（V-003）。真机一格：W-6.12 三格判据（V-004，`BUSINESS_CONFIRMED`）——用户 12-07 14:08 已认，`/tmp/ice-1207j.log` 只作旁证；0.384 秒那一格**只有无头证据**，登记文案不许越界（spec 事实 8）。合成按键唤不醒热键（事实 7），这类格子只能他本人按。
