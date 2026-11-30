Change: CHG-017
Version: v0.4
Spec-Hash: UNAPPROVED

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 annotate.rs 线样式能力：新增 LineStyle{Solid,Dashed,Dotted,DashDot} 四档＋四件线工具 Shape 变体加 style 字段；dash_segments(a,b,style,width,scale) 纯函数把一条线切成实段子段（段长以粗细档为基数×scale，不写死物理像素），paint_shape 里框四边/箭头杆与头/直线/铅笔折线改走切段→逐段 paint_segment，其余光栅基元不动；set_style 增样式入参供选中改样式（走既有 restyle，一次=一条撤销）；无头断言 Solid 与现状逐像素相等（H1）、Dashed 出现实-空-实交替且周期随档与 scale 变、Dotted 空段占比更大、改样式 bump revision、undo 回退、马赛克/序号/文字/橡皮不受 style 语义影响 | ice-translator | REQ-003
  Code/Test: crates/ice-app/src/system/annotate.rs
- [x] T-002 样式模型改每工具各存：ToolStyle{line_style,thickness_idx,color_idx}＋ToolState.styles 按工具一格（style_slot 索引），把 35 处 ts.thickness_idx/ts.color_idx 全局读点改为读当前工具那格，默认值仍是中档红（默认画面逐像素不变，写死字面量清零）；序号/文字/马赛克/橡皮同模型各存各的但不展开第二颗（Q-001 默认）；无头断言改 styles[Arrow] 后 styles[Line]/[Rect]/[Pencil] 不变、切工具读到各自值、新一轮截图复位、样式不进 config | ice-translator | REQ-002, REQ-004
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-003 二级样式药丸：选中 框/箭头/直线/铅笔 任一时在主药丸外侧再隔 GAP 浮出第二颗 Area（Foreground），三项各是一颗下拉——线样式（收起与弹出都画示例线，走 dash_segments 与落墨同一函数）、粗细（数字 2/4/7）、颜色（实心色块＋描边环，浅色块不糊）；三项与主药丸那两颗下拉出自同一支 style_dropdowns(with_line_style)，档名常量随呈现改判删除；其余工具与选区态不建该 Area（不计宽、不计翻转高度）；两颗作为一个整体翻（bar::fits_outside），外侧两边都不够时收进选区内、第二颗排主药丸上面（bar::inside_rect）；按下落在三块矩形上不许穿透起笔；无头与形状断言：只在这四件出现、三项写同一处、宽度算式与版式同口径、不新增 config 键 | ice-translator | REQ-001, REQ-004
  Code/Test: crates/ice-app/src/system/selection.rs, crates/ice-app/src/system/bar.rs, crates/ice-app/src/system/annotate.rs
- [x] T-004 选框宽高像素输入：Selection::size_px 为唯一读数出处（size_label/label_width 删除）＋纯函数 resize_keep_center(rect,w_px,h_px,field)（中心不动、经 to_pixels/px_to_point 同一漏斗、夹屏内、夹不住返回实际值）；两格做成贴在选区左上角的独立浮条（bar::readout_rect：外侧上方优先、顶到屏上缘收进框内、贴右缘整条左夹），不再挂药丸末段、bar_width 不再计它；回车或失焦生效并写回 next.rect，选框写回排在药丸与浮条都画完之后；空/非数字/≤0/超屏一律不改框且格子下一帧回正；格内打字不吃画布手势、格内回车不触发确认/复制/保存、esc 只退出该格（size_cell_id 一处出身份）；无头断言中心算术、2× 换算、非法零副作用、三档放置、与药丸分家 | ice-translator | REQ-005
  Code/Test: crates/ice-app/src/system/selection.rs, crates/ice-app/src/system/bar.rs, crates/ice-app/src/state.rs
- [x] T-005 比例锁定：ToolState.aspect_lock: Option<f32>＋药丸一颗原创线稿锁按钮（两态，激活淡底用 from_white_alpha，不许再犯 D-48 实心白）；按下锁当前框实际宽高比、再按解除、新一轮复位、锁定不改当前尺寸；resize 增加锁定分支（锚角不动点保持、按锁定比例反推另一轴）；T-004 输入格在锁定时改宽反推高/改高反推宽（以最后编辑格为准）；无头断言锁 16:9 后拖角仍 16:9、解锁恢复自由、输入反推算术、越界夹取后比例保持 | ice-translator | REQ-006
  Code/Test: crates/ice-app/src/system/bar.rs
- [x] T-006 回归与形状核查同步：主药丸 12 颗/对勾最后/右缘贴选区/翻转不压选区/工具选区互斥（含 patch150 只有 Select 段可委托选框）逐条保持；无标注未选工具时遮罩与现状逐像素相同；pill.rs 与贴图药丸零改动；截图链/热键/认窗/复制保存对勾语义零改动；cargo test --workspace 全绿、clippy -D warnings、cargo tree 零新增 crate 名、不新增 config 键、./sdd scan 过 | ice-translator | REQ-007, REQ-001, REQ-002, REQ-003, REQ-005, REQ-006, REQ-008
  Code/Test: crates/ice-app/src/system/bar.rs
- [x] T-007 文档回写与证据一次性留档：docs/06 加 W-17.1..W-17.4 真机走查项与无头用例口径、docs/07 登记本包改判（样式从全局共用改每工具各存、读数从只读文字改可输入宽高、新增比例锁与线样式能力，并注明承接 CHG-016 REQ-004 改样式那条路）；docs/ 在树指纹内，改完一次性重跑 check/record 全部 V-001..V-007，不留过期证据 | ice-translator | REQ-001, REQ-002, REQ-003, REQ-004, REQ-005, REQ-006, REQ-007, REQ-008
  Code/Test: docs/06-test-cases.md, docs/07-acceptance.md
- [x] T-008 选框大小的两条即时交互：① 工具态按下先问八个把手（on_crop_handle，容差沿用 HANDLE_RADIUS），落在把手上整段交回选框状态机、复用同一扇 crop_moving 门，预览那一格加 !ts.crop_moving；② 滚轮数 Event::MouseWheel 事件（不用 smooth_scroll_delta），一格＝宽高各 ±1 像素、下限 20 像素，扩缩走 resize_keep_center（中心唯一固定点），方向取负＝向上放大；生效条件含不在拖框途中、文字输入未开、指针没压在药丸/浮层上；无头断言优先级与门、一格 1 像素、中心不漂、往返不积累误差、接线不许回到累计量 | ice-translator | REQ-008
  Code/Test: crates/ice-app/src/system/bar.rs
- [ ] T-009 第二颗归属改判（v0.4，D-52）：新增纯函数 pill_target(tool,selected)→Option<Pill{Object(idx)|Assign(tool)}>（有选中号＝那一件对象的档、任何工具都一样；没选中才看工具；鼠标与没选工具都不给第二颗）＋pill_content（Object→shape_props 那一件的形状、Assign→tool_props、None→空表）；面板初值由 object_style(shape,scale) 从对象读回——按形状取 TEXT_SIZE/BADGE_RADIUS/THICKNESS 里同一张表、nearest_index 取最近档，量不出屏幕比例或折不回档位一律回落默认档；写回按 target 分两支且只在 working!=seed 时动手（Object 走 restyle_selected＋child.request_repaint()，Assign 只写该工具那一格），选中对象改样式 SHALL NOT 回写赋予档；整条删除 pre_style/pre_selected 那条跨帧回写（切工具那一帧静默改上一件选中对象的来源）；style_dropdowns 改成吃一格 &mut ToolStyle 使绘制与判档同源；无头判据：pill_target/pill_content 逐组合表、a_selected_object_shows_its_own_slots（直线/序号/文字画完改档再读回＋读不回给默认档）、鼠标那一格零指名读写、源码不再出现 pre_style/pre_selected；反向探针把规则退回旧口径时这两条同时红 | ice-translator | REQ-001, REQ-002, REQ-003, REQ-007
  Code/Test: crates/ice-app/src/system/selection.rs, crates/ice-app/src/system/mod.rs
