Change: CHG-017
Version: v0.1
Spec-Hash: 3cec50dd5eae4c5baf40ed37f59dfd30d65d70101cefd15b0c42651f267e09b4

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 annotate.rs 线样式能力：新增 LineStyle{Solid,Dashed,Dotted,DashDot} 四档＋四件线工具 Shape 变体加 style 字段；dash_segments(a,b,style,width,scale) 纯函数把一条线切成实段子段（段长以粗细档为基数×scale，不写死物理像素），paint_shape 里框四边/箭头杆与头/直线/铅笔折线改走切段→逐段 paint_segment，其余光栅基元不动；set_style 增样式入参供选中改样式（走既有 restyle，一次=一条撤销）；无头断言 Solid 与现状逐像素相等（H1）、Dashed 出现实-空-实交替且周期随档与 scale 变、Dotted 空段占比更大、改样式 bump revision、undo 回退、马赛克/序号/文字/橡皮不受 style 语义影响 | ice-translator | REQ-003
  Code/Test: crates/ice-app/src/system/annotate.rs
- [x] T-002 样式模型改每工具各存：ToolStyle{line_style,thickness_idx,color_idx}＋ToolState.styles 按工具一格（style_slot 索引），把 35 处 ts.thickness_idx/ts.color_idx 全局读点改为读当前工具那格，默认值仍是中档红（默认画面逐像素不变，写死字面量清零）；序号/文字/马赛克/橡皮同模型各存各的但不展开第二颗（Q-001 默认）；无头断言改 styles[Arrow] 后 styles[Line]/[Rect]/[Pencil] 不变、切工具读到各自值、新一轮截图复位、样式不进 config | ice-translator | REQ-002, REQ-004
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-003 二级样式药丸：选中 框/箭头/直线/铅笔 任一时在主药丸下方再隔 GAP 浮出第二颗 Area（Foreground），含三项——线样式示例线（原创线稿非文字）、粗细数字（显示 THICKNESS 整数值而非细中粗）、颜色色块（PALETTE 实心块，选中加白描边环，浅色块不许与药丸底糊）；其余工具与选区态不建该 Area（宽度高度零占位）；bar.rs 新增 style_bar_rect 与样式药丸宽度函数，两颗作为一个整体参与翻转判据且都不许压住选区；控件写 ts.styles[tool]，色块/示例上按下不许穿透画布起笔；无头与形状断言：只在这四件出现、颗内三项写同一处、不新增 config 键 | ice-translator | REQ-001, REQ-004
  Code/Test: crates/ice-app/src/system/annotate.rs
- [x] T-004 选框宽高像素输入：Selection::size_px＋纯函数 resize_keep_center(rect,w_px,h_px,field)（中心不动、经 to_pixels/px_to_point 同一漏斗、夹屏内、夹不住返回实际值）；药丸读数由 ui.label 换成两个整数 TextEdit 格（宽/高），回车或失焦生效并写回 next.rect（与拖把手同一个 next，不旁路几何）；空/非数字/≤0/超屏一律不改框并把格内值回写为当前真实尺寸；bar_width 计入两格定宽；格内打字不吃画布手势；无头断言中心不动算术、2× 屏换算与 to_pixels 一致、夹取回填显示实际值、非法输入零副作用、不触发确认/复制/保存 | ice-translator | REQ-005
  Code/Test: crates/ice-app/src/state.rs
- [ ] T-005 比例锁定：ToolState.aspect_lock: Option<f32>＋药丸一颗原创线稿锁按钮（两态，激活淡底用 from_white_alpha，不许再犯 D-48 实心白）；按下锁当前框实际宽高比、再按解除、新一轮复位、锁定不改当前尺寸；resize 增加锁定分支（锚角不动点保持、按锁定比例反推另一轴）；T-004 输入格在锁定时改宽反推高/改高反推宽（以最后编辑格为准）；无头断言锁 16:9 后拖角仍 16:9、解锁恢复自由、输入反推算术、越界夹取后比例保持 | ice-translator | REQ-006
- [ ] T-006 回归与形状核查同步：主药丸 12 颗/对勾最后/右缘贴选区/翻转不压选区/工具选区互斥（含 patch150 只有 Select 段可委托选框）逐条保持；无标注未选工具时遮罩与现状逐像素相同；pill.rs 与贴图药丸零改动；截图链/热键/认窗/复制保存对勾语义零改动；cargo test --workspace 全绿、clippy -D warnings、cargo tree 零新增 crate 名、不新增 config 键、./sdd scan 过 | ice-translator | REQ-007, REQ-001, REQ-002, REQ-003, REQ-005, REQ-006
- [ ] T-007 文档回写与证据一次性留档：docs/06 加 W-17.1..W-17.4 真机走查项与无头用例口径、docs/07 登记本包改判（样式从全局共用改每工具各存、读数从只读文字改可输入宽高、新增比例锁与线样式能力，并注明承接 CHG-016 REQ-004 改样式那条路）；docs/ 在树指纹内，改完一次性重跑 check/record 全部 V-001..V-007，不留过期证据 | ice-translator | REQ-001, REQ-002, REQ-003, REQ-004, REQ-005, REQ-006, REQ-007
