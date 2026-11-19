Change: CHG-017
Version: v0.1
Spec-Hash: 3cec50dd5eae4c5baf40ed37f59dfd30d65d70101cefd15b0c42651f267e09b4

# CHG-017 · Design

## 实现方案

- 仓库：`ice-translator`（分支 main，基线 `a216b86`＝patch151 遮罩药丸靠右下；CHG-016 v0.2 IMPLEMENTING 做到 T-005）。
- 涉及文件（三件，全在遮罩侧）：
  - `crates/ice-app/src/system/annotate.rs`：新增 `LineStyle` 枚举（Solid/Dashed/Dotted/DashDot）＋四件线工具 `Shape` 变体加 `style` 字段；`paint_segment` 之上加**段生成**（把一条线段按样式切成若干实段子段再逐段落墨），其余光栅基元（`stamp_line`/`arrow_head`/`blend_straight`/`composite_into`/`mosaic_*`/`for_each_covered_pixel`）**一字不动**——停止条件 1 要破就先停。
  - `crates/ice-app/src/system/selection.rs`：`ToolState` 的样式从两份全局索引（`thickness_idx`/`color_idx`，35 处读取）改成**按工具一份**（`styles: [ToolStyle; N]`，N=工具数，索引由工具枚举定）；新增第二颗样式药丸的绘制与命中；尺寸读数从 `ui.label` 换成两个 `TextEdit` 整数格＋一条纯函数 `resize_keep_center`；新增比例锁状态与把手约束。
  - `crates/ice-app/src/system/bar.rs`：第二颗药丸的定位（在主药丸下方再隔一格 `GAP`、右缘同样贴选区、两颗作为一个整体参与翻转判据）与宽度函数（样式示例格＋数字格＋色块排）。
- 总原则：
  1. **样式只有一个来源**：控件写 `ToolState.styles[tool]`，落墨/预览/二次编辑三处都从同一处读；不许出现"预览用 A、落墨用 B"。
  2. **像素换算只有一个漏斗**：宽高输入、比例反推、夹取回填全部经 `Field::to_pixels` / `px_to_point` 这一条（patch120 立的规矩，patch150 又钉过一次），停止条件 2。
  3. **默认档不许变样**：`LineStyle::Solid` 的落墨必须与现状逐像素相同（H1 回归），停止条件 3。
  4. **运行态不进 config**：样式、比例锁、输入格内容都不写 `config.toml`，新一轮截图复位（与 CHG-016 的对象列表/撤销栈同口径）。
- 前置：CHG-016 T-004/T-005 已把"选中对象改样式"这条路打通（`restyle`/`set_style`），本包的"选中后改线样式"是往同一条路上再加一项，不新开机制。侧车（T-007）未做，故 `Shape` 加字段无历史数据迁移。

## REQ-001 实现与验证

- 实现：主药丸绘制后，若 `ts.tool ∈ {Rect, Arrow, Line, Pencil}` 追加一个 `Area`（`Order::Foreground`，`fixed_pos` 由 `bar::style_bar_rect(main_bar, …)` 给出）放三项控件；不在这四件时整个 Area 不建（宽度/高度都不参与布局，无占位）。三项都写 `ts.styles[tool]`。
- 验证：V-006 形状核查（第二颗只在这四件分支里出现、其余工具不建 Area）；V-001 无头（选中态→样式表只动那一件对应工具项）；V-007 真机 W-17.1 看两颗药丸的位置、缝、是否压选区、点色块会不会穿透起笔。

## REQ-002 实现与验证

- 实现：`struct ToolStyle { line_style: LineStyle, thickness_idx: usize, color_idx: usize }`，`ToolState.styles: [ToolStyle; 8]`（八件工具各一格，索引 `style_slot(tool)`）；把 35 处 `ts.thickness_idx`/`ts.color_idx` 读点改成读"当前工具那一格"；默认值仍是现在的全局默认（中档、红色），所以**默认画面逐像素不变**。写死的默认字面量清零。
- 验证：V-001 无头（改 styles[Arrow] 后 styles[Line] 不变；切工具读到各自值；新一轮复位）；V-006 形状核查（不再有裸 `ts.thickness_idx` 全局读点）；V-007 真机：箭头改虚线粗 7 蓝，切直线仍是原来那套。

## REQ-003 实现与验证

- 实现：`LineStyle` 四档；`dash_segments(a, b, style, width, scale) -> Vec<((f32,f32),(f32,f32))>` 纯函数把一条线切成实段子段（段长以粗细档为基数×scale，不写死像素），`paint_shape` 里四件线工具改走"切段→逐段 `paint_segment`"；框的四条边、箭头杆＋头、直线、铅笔折线同一条函数；预览侧 egui 用 `Stroke { style: PathStrokeStyle/Dashed }`（0.37 若只有 dash 模式则按 dash 画，与落墨同源读同一档）；`set_style` 增样式入参，选中对象改样式走既有 `restyle`（一次＝一条撤销）。
- 验证：V-001 无头（Solid 与现状逐像素相等＝H1；Dashed 落墨出现"实-空-实"交替且周期与档匹配；Dotted 空段占比更大；改样式后 revision bump、undo 回退）；V-007 真机看虚线在 1×/2× 屏上的观感与烧录一致性。

## REQ-004 实现与验证

- 实现：粗细项显示 `THICKNESS[i]` 的整数值（"2/4/7"）而非 `THICKNESS_NAMES`；颜色项画 `PALETTE[i]` 实心圆/方色块，选中那一块加白描边环（浅色块靠描边与药丸底色分开，不许糊）；线样式项画一小段示例线（实/虚/点/长短划各自的样子），不用文字。三处都不引入字符图标（D-5 那族缺陷前科）。
- 验证：V-001 无头（档位数量与取值不变：3 档 6 色，只有呈现换）；V-007 真机判"色块看不分得清吗""示例线认得出吗"——观感只有用户眼睛能定。

## REQ-005 实现与验证

- 实现：`Selection::size_px(field) -> Option<(w,h)>` 与纯函数 `resize_keep_center(rect, new_w_px, new_h_px, field) -> Rect`（中心不动、换算回点空间、夹屏内、夹不住时返回实际值）；药丸上两个 `TextEdit::singleline` 整数格（宽/高），回车或失焦生效，生效走 `next.rect = …`（与拖把手同一个 `next`，不旁路）；非法输入（空/非数字/≤0/超屏）→ 不改框、把格内值回写成当前真实尺寸；`bar_width` 计入两格定宽；格内打字不吃画布手势（沿用 `is_pointer_over_egui`＋`on_bar` 两条护栏）。
- 验证：V-001 无头（中心不动的算术、夹取回填、非法输入零副作用、2× 屏 px↔点换算与 `to_pixels` 一致）；V-007 真机：输入 800×600 框以中心扩到 800×600；贴屏边输入超大值→框停在屏内且数字显示实际尺寸。

## REQ-006 实现与验证

- 实现：`ToolState.aspect_lock: Option<f32>`（w/h，锁定时取当前框实际比例）＋药丸上一颗原创线稿按钮（锁/解锁两态，激活态用 `from_white_alpha` 那套淡底，不许再犯 D-48 的实心白）；`resize(rect, index, to)` 增加"锁定则按锁定的比例反推另一轴"的分支（锚角不动点语义保持）；REQ-005 的输入格在锁定时：改宽→高=宽/比例，改高→宽=高×比例（以最后编辑格为准）；新一轮截图复位为 `None`。
- 验证：V-001 无头（锁 16:9 后拖角仍是 16:9；解锁恢复自由；输入反推算术；越界夹取后比例保持）；V-007 真机 W-17.3 手感与锁定态看得出来。

## REQ-007 实现与验证

- 实现：不改 `pill.rs`（两颗药丸宽度构成不同，各自算）；不改截图链/热键/认窗；不新增 crate、不新增 config 键；既有形状核查逐条同步（12 颗、对勾最后、右缘贴选区、翻转不压选区、patch150 的"只有 Select 段可委托选框"）。
- 验证：V-002 workspace 全量、V-003 clippy -D warnings、V-004 cargo tree 零新增 crate 名、V-005 ./sdd scan、V-006 形状 grep、V-007 真机回归（无标注未选工具时与现状逐像素同）。

## 影响与回滚

- 影响面：遮罩工具条多一颗药丸（界面变长一截，选区靠下缘时两颗一起翻）；`Shape` 加字段（序列化面只在侧车里，侧车未实现⇒无迁移）；`ToolState` 结构变化（运行态，跨轮作废，无持久化影响）；引擎落墨多一层切段（性能：段数≈线长/段长，铅笔长笔画段数最多，需在 V-001 里带一条"长铅笔线渲染耗时不显著劣化"的观察，不做硬阈值）。
- 回滚：四笔独立提交可逐笔 `git revert`（引擎样式 → 每工具样式 → 二级药丸 → 宽高/比例），每笔都只碰遮罩；遮罩活路径真机报缺陷按停止条件 4 单笔退回，不攒。
- 不改的东西：贴图药丸、烧录语义、翻译链、config 结构、热键、CHG-016 的对象模型与撤销语义。

## 验证层次

- 本地无头：V-001（ice-app 定向：线样式段图案与 Solid H1 逐像素、每工具样式独立、中心扩缩与夹取回填、比例锁反推、非法输入零副作用、二级药丸只在这四件出现）、V-002（workspace 全量回归）、V-003（clippy -D warnings）、V-004（cargo tree 零新增 crate 名＋config 键零新增）、V-005（./sdd scan）、V-006（形状 grep：样式读取单点、宽高换算只走 to_pixels 漏斗、第二颗出现条件、pill.rs 未被牵连）。
- 业务验收：V-007 / W-17.1–W-17.4 用户真机——① 选箭头/直线/框/铅笔才展开第二颗，位置与翻转不压选区；② 箭头改虚线不影响直线；③ 虚线/点线/长短划画出来与预览、烧录、贴图显示一致，实线与现在一样；④ 输入宽高以中心扩缩、贴边夹取、数字显示实际值；⑤ 比例锁定后拖角与输入都守比例；⑥ 色块/数字/示例线认得出、浅色块不发糊。观感与手感只有用户眼睛能判，不许拿日志或无头用例冒充。
- 无沙箱/生产操作；不 push（待批队列纪律）。
