Change: CHG-017
Version: v0.3
Spec-Hash: 1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

（上面那颗 `1fbfa639…` 随 2026-11-30 的 revise 作废：`spec.md` 改了内容，v0.4 的新 hash 等用户重新 `./sdd approve` 时才产生，批准之前不许 seal-plan。）

# CHG-017 · Design

## 实现方案

- 仓库：`ice-translator`（分支 main，基线 `a216b86`＝patch151 遮罩药丸靠右下；CHG-016 v0.2 IMPLEMENTING 做到 T-005）。
- 涉及文件（三件，全在遮罩侧）：
  - `crates/ice-app/src/system/annotate.rs`：新增 `LineStyle` 枚举（Solid/Dashed/Dotted/DashDot）＋四件线工具 `Shape` 变体加 `style` 字段；`paint_segment` 之上加**段生成**（把一条线段按样式切成若干实段子段再逐段落墨），其余光栅基元（`stamp_line`/`arrow_head`/`blend_straight`/`composite_into`/`mosaic_*`/`for_each_covered_pixel`）**一字不动**——停止条件 1 要破就先停。v0.3 只动 `Shape::set_style` 的 `Serial` 那一支：半径跟着"大小"改（用户 2026-11-23 拍板"顺手修"，先前选中序号改大小是点了没反应的）。
  - `crates/ice-app/src/system/selection.rs`：`ToolState` 的样式从两份全局索引（`thickness_idx`/`color_idx`，35 处读取）改成**按工具一份**（`styles: [ToolStyle; N]`，N=工具数，索引由工具枚举定）；v0.3 新增 `Prop` 属性表（第一颗不再有属性控件，第二颗显示哪几项由这张表一处决定）；尺寸读数从 `ui.label` 换成两个 `TextEdit` 整数格＋一条纯函数 `resize_keep_center`；新增比例锁状态与把手约束。
  - `crates/ice-app/src/system/bar.rs`：第二颗药丸的定位（在主药丸下方再隔一格 `GAP`、右缘同样贴选区、两颗作为一个整体参与翻转判据）与宽度函数（v0.3：`props_width(&[f32])` **按项数汇总**，空表给 0；不再是写死三颗的 `style_width([f32;3])`）。槽宽的单点出处回到 `selection::Prop::slot_width`。
- 总原则：
  1. **样式只有一个来源**：控件写 `ToolState.styles[tool]`，落墨/预览/二次编辑三处都从同一处读；不许出现"预览用 A、落墨用 B"。
  2. **像素换算只有一个漏斗**：宽高输入、比例反推、夹取回填全部经 `Field::to_pixels` / `px_to_point` 这一条（patch120 立的规矩，patch150 又钉过一次），停止条件 2。
  3. **默认档不许变样**：`LineStyle::Solid` 的落墨必须与现状逐像素相同（H1 回归），停止条件 3。
  4. **运行态不进 config**：样式、比例锁、输入格内容都不写 `config.toml`，新一轮截图复位（与 CHG-016 的对象列表/撤销栈同口径）。
- 前置：CHG-016 T-004/T-005 已把"选中对象改样式"这条路打通（`restyle`/`set_style`），本包的"选中后改线样式"是往同一条路上再加一项，不新开机制。侧车（T-007）未做，故 `Shape` 加字段无历史数据迁移。

## REQ-001 实现与验证

- 实现：`bars_of` 一次算出**三块矩形**（主药丸、第二颗属性药丸、REQ-005 的读数条），绘制与"按下落在哪"的判定读同一处。
  **v0.3：第一颗不再挂属性下拉**（`opts_in_bar` 与它的宽度开关一起删掉，`bar_width` 只按线稿颗算，与手上是哪件工具无关）。
  第二颗显示**哪几项**由一支表决定：`enum Prop { LineStyle, Thickness, Color }` ＋ `tool_props` / `shape_props` / `pill_props`
  （四件线工具三项、序号/文字＝大小＋颜色、马赛克/橡皮＝只有大小、鼠标跟着选中那一件走，没选中就没有这一颗）。
  这一帧的 `props` **只判一次**，同时喂给：宽度（`style_bar(props)`→`bar::props_width`，空表给 `None` 而不是零宽黑底）、
  命中矩形（`bars_of` 两处调用）、绘制（`style_dropdowns(ui, ts, tool, props)` 逐项画）、
  以及选中改样式那道门（`restyle_line_style(props.contains(&LineStyle), …)`——旧的"按工具判"改成"按这一帧有没有这项判"，
  否则序号/文字/马赛克/橡皮展开第二颗之后会拿着自己格子里的默认实线把箭头的虚线压回去）。
  三项写的都是 `ts.style_of(tool)` 那一格，由 `style_dropdowns` 一支函数出——**总共只有这三颗，且只画在第二颗里**。
  定位 `bar::style_bar_rect(main_bar, size, side, bounds)`；翻转高度按"主药丸＋GAP＋第二颗"整体判（`bar::fits_outside`），
  三档放置：下方外侧→上方外侧→两边都不够时 `bar::inside_rect` 收进选区内、第二颗排主药丸上面。
- 验证：V-001 无头（`the_second_pill_holds_every_property_the_tool_actually_reads` 那张表逐工具钉死：有无第二颗＝表空判据、
  橡皮/马赛克不许挂颜色、序号/文字/马赛克/橡皮/鼠标不许挂线样式、鼠标跟着选中走、表内不重复且不超三项、
  属性控件只出现在第二颗那一处、第一颗宽度与工具无关；`the_two_pills_flip_as_one_unit_and_never_cover_the_crop` 整体翻转与不压选区；
  `the_pills_go_inside_the_crop_when_neither_side_fits` 第三档；`the_style_pill_width_matches_its_own_layout` 按项数逐张表核宽）；
  V-006 形状核查（`the_size_readout_is_not_in_the_pill_and_blocks_canvas_gestures` 里把源码抹掉空白再比：
  `bars_of(` 只许三处＝定义＋两处调用，两处都吃同一份 `props`，`pill_props` 一帧只判一次——判据不能跟着 `cargo fmt` 的换行走）；
  V-007 真机 W-17.1 看每颗工具下面的第二颗项数对不对、位置与缝、整屏那种是否收进选框、点下拉会不会穿透起笔。
- **v0.4 改判后（2026-11-30，D-52）**：第二颗归谁由一支纯函数定——`pill_target(tool, selected) -> Option<Pill>`，
  `enum Pill { Object(usize), Assign(Tool) }`：**有选中号就是 `Object`（手上是哪件工具都一样）**；没选中才看工具（鼠标与"没选工具"都给 `None`）。
  表由 `pill_content(objects, target)` 出：`Object` → `shape_props(那一件自己的形状)`、`Assign` → `tool_props(工具)`、`None` → 空表（空表＝不建 Area、不计宽、不计翻转高度，与 v0.3 同一条判据）。
  这一帧的 `target` **只判一次**，同时喂给表、初值、写回三处（判两次就会出现"表是对象的、写回是工具的"）。
  **初值**：`Assign` 读 `ts.styles[style_slot(tool)]`；`Object` 由 `object_style(shape, scale)` **从对象自己读回**——
  按形状取**同一张档位表**（文字 `TEXT_SIZE`、序号 `BADGE_RADIUS`、其余 `THICKNESS`），物理像素÷scale 后取**最近档**（`nearest_index`），
  颜色取 `PALETTE` 中精确相等那一项的下标；量不出屏幕比例或折不回档位 ⇒ 回落默认档（不猜）。
  **写回**：`working != seed` 才动手，仍按 `target` 分两支——`Assign` 写那一格；`Object` 走既有 `restyle_selected`（一次＝一条撤销）
  ＋ `child.request_repaint()`（只改对象列表时 `ts` 没变，"工具态变了才叫醒自己"那句不点亮，不补这一下要等下一次指针移动才看得见）。
  **删除**：`pre_style`/`pre_selected` 那一整块跨帧回写（v0.3 用它把"选中对象的档"追平工具档，正是 D-52 两条现象的同源病灶）。
  验证：判据表并进 `the_second_pill_holds_every_property_the_tool_actually_reads`（`pill_target`/`pill_content` 逐组合钉死），
  另加 `a_selected_object_shows_its_own_slots`（直线/序号/文字三件"画完改档再读回"往返 ＋ 读不回时的默认档）；
  反向探针：把 `pill_target` 退回"只有鼠标才有对象档"这一条旧规则，上述两条判据同时红。

## REQ-002 实现与验证

- 实现：`struct ToolStyle { line_style: LineStyle, thickness_idx: usize, color_idx: usize }`，`ToolState.styles: [ToolStyle; 8]`（八件工具各一格，索引 `style_slot(tool)`）；把 35 处 `ts.thickness_idx`/`ts.color_idx` 读点改成读"当前工具那一格"；默认值仍是现在的全局默认（中档、红色），所以**默认画面逐像素不变**。写死的默认字面量清零。
- 验证：V-001 无头（改 styles[Arrow] 后 styles[Line] 不变；切工具读到各自值；新一轮复位）；V-006 形状核查（不再有裸 `ts.thickness_idx` 全局读点）；V-007 真机：箭头改虚线粗 7 蓝，切直线仍是原来那套。
- **v0.4 改判后**：这一格正式定名为**赋予档**（只影响之后画出的对象）。鼠标那一格（`style_slot(Tool::Select)`＝0）自此**既无读者也无写入者**——
  形状断言 `!body.contains("style_of(Tool::Select)") && !body.contains("style_slot(Tool::Select)")` 钉住，数组仍按 `STYLE_SLOTS` 定长（工具枚举九支，索引不能空跳）；
  跨帧回写删除后，"切工具那一帧把新工具档静默盖到上一件选中对象"这条路在源码里不存在（判据 `!body.contains("pre_selected") && !body.contains("pre_style")`）。

## REQ-003 实现与验证

- 实现：`LineStyle` 四档；`dash_segments(a, b, style, width, scale) -> Vec<((f32,f32),(f32,f32))>` 纯函数把一条线切成实段子段（段长以粗细档为基数×scale，不写死像素），`paint_shape` 里四件线工具改走"切段→逐段 `paint_segment`"；框的四条边、箭头杆＋头、直线、铅笔折线同一条函数；预览侧 egui 用 `Stroke { style: PathStrokeStyle/Dashed }`（0.37 若只有 dash 模式则按 dash 画，与落墨同源读同一档）；`set_style` 增样式入参，选中对象改样式走既有 `restyle`（一次＝一条撤销）。
- 验证：V-001 无头（Solid 与现状逐像素相等＝H1；Dashed 落墨出现"实-空-实"交替且周期与档匹配；Dotted 空段占比更大；改样式后 revision bump、undo 回退）；V-007 真机看虚线在 1×/2× 屏上的观感与烧录一致性。
- **v0.4 改判后**：`restyle_line_style(props.contains(&Prop::LineStyle), working.line_style)` 里那份 `props` 取的是**那一件形状**的表（`shape_props`），不再是手上工具的表——
  否则选中一件序号去改颜色时，序号表没有线样式这一项，就会把默认实线压回对象（与 v0.3 那条"按这一帧有没有这项判"同一个道理，只是判据换了主语）。
  线样式与粗细/颜色三格同源：面板显示的初值来自对象本身，落墨与烧录读回的也是同一份，不许"面板实、画出来虚"。

## REQ-004 实现与验证

- 实现：三颗下拉**收起与弹出都给同一种读数**——粗细是 `thickness_label`（`THICKNESS` 整数），颜色是 `color_swatch`（实心圆＋环：选中白环 2.0、未选中灰环 1.0，浅色块不糊），线样式是 `sample_line`→`stroke_by_style`→`annotate::dash_segments`（**与落墨同一个切段函数**，疏密随粗细档变）；ComboBox 按钮只认文字，故给它空白占位再把示例线/色块画在按钮自己的矩形上。档名常量 `THICKNESS_NAMES`/`PALETTE_NAMES` 无读者，随实现删除。三处都不引入字符图标（D-5 那族前科）。
- 验证：V-001 无头（`tier_counts_and_defaults_are_unchanged` 钉住 3 档 6 色与默认中档 4 点、默认红；`the_style_pill_writes_the_slot_the_ink_reads` 钉住下拉只有三颗且出自同一支函数）；V-007 真机判"下拉里数字/色块/示例线认不认得出、浅色块发不发糊"——观感只有用户眼睛能定。

## REQ-005 实现与验证

- 实现：`Selection::size_px` 是唯一读数出处（`size_label`/`label_width` 已删）＋纯函数`resize_keep_center(rect, w_px, h_px, field)`（中心不动、只经 `to_pixels`/`px_to_point` 这一条漏斗、夹屏内、夹不住返回实际值）。位置：**独立的一粒浮条贴在选区左上角**（`bar::readout_rect`：外侧上方优先、顶到屏上缘收进框内、贴右缘整条左夹），不再挂药丸末段，`bar_width` 也不再计它；量不出像素时整条不出现。两格 `size_cell` 的宽**按内容现量**（179/181：`readout_sizes`→`cell_w`＝文字区现量＋光标位＋框那一截；`desired_width` 收的是**外宽**，egui 自己再扣 `Frame::total_margin`，所以这里不许再减第二遍——减了就是"还是显示不全"那 6 点）、回车或失焦提交（`parse_size_cell` 校验：空/非数字/≤0/超屏一律不改框，未编辑时格子每帧等于真实尺寸）；`ToolState.size_w_text/size_h_text/size_focused` 是运行态；焦点门把"格内回车"与"确认并钉住"分开（esc 只退出该格，`size_cell_id` 一处出身份，闭包外交回焦点）；**选框写回挪到两颗药丸与读数条都画完之后**，否则提交结果赶不上这一帧存盘（D-44 同族顺序错）。
- 验证：V-001 无头（`typing_a_pixel_size_resizes_around_the_center` 中心算术与 2× 换算、`an_illegal_typed_size_changes_nothing` 非法零放行、`the_size_readout_sits_at_the_crops_top_left_corner` 三档放置、`the_size_readout_is_not_in_the_pill_and_blocks_canvas_gestures` 与药丸分家＋护栏）；V-007 真机：左上角有读数条、输入 1200×400 框以中心扩到那个尺寸、贴屏边显示实际值、格内回车不会顺手钉住。

## REQ-006 实现与验证

- 实现：`ToolState.aspect_lock: Option<f32>`（w/h，锁定时取当前框实际比例）＋药丸上一颗原创线稿按钮（锁/解锁两态，激活态用 `from_white_alpha` 那套淡底，不许再犯 D-48 的实心白）；`resize(rect, index, to)` 增加"锁定则按锁定的比例反推另一轴"的分支（锚角不动点语义保持）；REQ-005 的输入格在锁定时：改宽→高=宽/比例，改高→宽=高×比例（以最后编辑格为准）；新一轮截图复位为 `None`。
- 验证：V-001 无头（锁 16:9 后拖角仍是 16:9；解锁恢复自由；输入反推算术；越界夹取后比例保持）；V-007 真机 W-17.3 手感与锁定态看得出来。

## REQ-007 实现与验证

- 实现：不改 `pill.rs`（`bar::side` 的语义由新抽出的 `fits_outside` 承担，贴图那条逐字不变）；不改截图链/热键/认窗；不新增 crate、不新增 config 键；既有形状核查逐条同步（12 颗、对勾最后、右缘贴选区、翻转不压选区），其中 patch150 的"只有 Select 段可委托选框状态机"**由 REQ-008 有意放宽**——落在八个把手上时任何工具都委托，框内空白处仍归当前工具。
- 验证：V-002 workspace 全量、V-003 clippy -D warnings、V-004 cargo tree 零新增 crate 名、V-005 ./sdd scan、V-006 形状 grep、V-007 真机回归（无标注未选工具时与现状逐像素同）。

## REQ-008 实现与验证

- 实现：**把手优先**——工具态按下先问 `on_crop_handle(rect, here)`（容差沿用状态机自己的 `HANDLE_RADIUS`，
  两处各写一个数就会出现"看着能抓、实际抓不到"）；落在把手上就 `next.press` ＋ 复用**同一扇** `crop_moving` 门，
  拖逐帧 `drag`、松手 `release`，并给预览那一格加 `!ts.crop_moving`（否则拖把手同时画一支假箭头）。
  **滚轮**——数 `egui::Event::MouseWheel` 事件（每格记一格，不用 `smooth_scroll_delta` 那个平滑累计量：
  它对"鼠标一格多少点"没有稳定定义，触控板一次挥动可给上百点，按百分比换算就是"太快"的来源），
  `wheel_step_px((w,h), notches)`＝宽高各 ±1 像素、下限 20 像素，扩缩仍走 `resize_keep_center`（中心唯一固定点）；
  生效条件：有有效框、指针落在框上、不在拖框途中、文字输入没开、指针没压在药丸/浮层上；
  方向在取事件处定成"向上滚＝放大"（`let d = -delta.y;`），要反只改这个符号。
- 验证：V-001 无头（`crop_handles_win_over_a_new_stroke_in_tool_state` 门与优先级、
  `the_wheel_resizes_around_the_crop_center_only` 一格 1 像素／中心不漂／往返不积累误差／下限／贴边夹取／
  接线不许回到累计量）；V-007 真机 W-17.5 手感：拉把手是否改框而不是画箭头、滚轮一格一格是否够细、方向对不对（Q-005）。

## 影响与回滚

- 影响面：遮罩工具条多一颗药丸（界面变长一截，选区靠下缘时两颗一起翻）；`Shape` 加字段（序列化面只在侧车里，侧车未实现⇒无迁移）；`ToolState` 结构变化（运行态，跨轮作废，无持久化影响）；引擎落墨多一层切段（性能：段数≈线长/段长，铅笔长笔画段数最多，需在 V-001 里带一条"长铅笔线渲染耗时不显著劣化"的观察，不做硬阈值）。
- 回滚：按笔可逐笔 `git revert`（引擎样式 → 每工具样式 → 二级药丸(含返工成三颗下拉) → 把手优先＋滚轮 → 宽高输入 → 读数条挪到左上角 → 整屏收进框内 → **属性全部搬进第二颗(表驱动)** → **第二颗归属改判：选中即对象档、删跨帧回写、鼠标无赋予**），每笔都只碰遮罩；遮罩活路径真机报缺陷按停止条件 4 单笔退回，不攒。
- v0.4 的影响面：只动 `selection.rs` 第二颗那一段（新增 `Pill`/`pill_target`/`pill_content`/`object_style`/`nearest_index`，删 `pre_style`/`pre_selected` 那一块跨帧回写，`style_dropdowns` 改成吃一格 `&mut ToolStyle`）；`annotate.rs` 引擎、`bar.rs` 版式、贴图侧、config 一字未动。
- 不改的东西：贴图药丸、烧录语义、翻译链、config 结构、热键、CHG-016 的对象模型与撤销语义。

## 验证层次

- 本地无头：V-001（ice-app 定向：线样式段图案与 Solid H1 逐像素、每工具样式独立、中心扩缩与夹取回填、比例锁反推、非法输入零副作用、二级药丸只在这四件出现）、V-002（workspace 全量回归）、V-003（clippy -D warnings）、V-004（cargo tree 零新增 crate 名＋config 键零新增）、V-005（./sdd scan）、V-006（形状 grep：样式读取单点、宽高换算只走 to_pixels 漏斗、第二颗出现条件、pill.rs 未被牵连）。
- 本地无头新增：V-008（REQ-008 两条即时交互的判据：把手优先那扇门与滚轮一格 1 像素的算术，含"接线不许回到平滑累计量"这一条形状断言）。
- 业务验收：V-007 / W-17.1–W-17.6 用户真机——① 选箭头/直线/框/铅笔才展开第二颗，位置与缝、整屏那种收进框内、点下拉不穿透起笔；② 箭头改虚线不影响直线；③ 虚线/点线/长短划画出来与预览、烧录、贴图显示一致，实线与现在一样；④ 输入宽高以中心扩缩、贴边夹取、数字显示实际值；⑤ 比例锁定后拖角与输入都守比例；⑥ 色块/数字/示例线认得出、浅色块不发糊；⑦ **v0.4 三下**：切工具后面板显示**该工具自己的**赋予档（不是上一件那格）、鼠标选中某件对象后面板显示**那一件**的档且改它只改那一件、鼠标没选中就没有第二颗（2026-11-30 用户真机已过）。观感与手感只有用户眼睛能判，不许拿日志或无头用例冒充。
- 无沙箱/生产操作；不 push（待批队列纪律）。
