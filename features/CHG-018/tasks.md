Change: CHG-018
Version: v0.1
Spec-Hash: f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 annotate.rs 多行排版与几何一处定义：新增 text_lines(text) 用 split('\n')（不用 lines()，它会吞尾空行、空行要占一行高）＋纯函数 text_layout(text,font_size,metrics)->(每行宽, 最宽行宽, 行数, 行高=line_height(font_size))；paint_shape 的 Shape::Text 分支改为逐行 stamp_line、y 每行推进一个行高（stamp_line/BlockPlan 本体不动，只是多次调用）；hit_dist 与 bbox 的 Text 分支都改读同一个 text_layout（宽=最宽行、高=行数×行高），落墨/命中/包围盒三处不许各算各的；无头断言 单行输出与现状逐像素相同（H1）、'a\n\nb' 高=2 行宽=最宽行、'a\n\nb' 三行含空行占位、全换行/全空白不落对象 | ice-translator | REQ-003, REQ-004
  Code/Test: crates/ice-app/src/system/annotate.rs
- [x] T-002 selection.rs 回车换行＋失焦落字＋esc 取消：keys 状态机 Enter 分支改为'输入开着→往缓冲插入 \n、不 commit、不确认遮罩'，输入没开时与现状一致（Enter 仍确认）；核对并保留三条既有失焦落字路径（按下落在 input_rect 外、药丸切工具、对勾/复制/保存/固定热键出口前）各自只 commit 一次不双落；esc 保持清 text_input+editing_text 不落字且不退遮罩（Q-001 默认）；无头断言 Enter 不再触发 commit、三条路径各落一次、esc 后对象列表不变、无输入时 Enter 仍出 Confirm | ice-translator | REQ-001
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-003 输入控件改多行：TextEdit::singleline→multiline，desired_rows 随行数、desired_width 按最宽行算并夹在选区宽内；外层仍只有一层淡边（patch155 单层框不许回潮）、text_color/font 仍读文字工具那一格（patch156 不许退化）；input_rect 必须覆盖全部行——否则点在第二行会被判成'框外'而误触发落字；无头断言 行数→高度单调增、input_rect 覆盖末行、控件不压药丸不跑出屏 | ice-translator | REQ-002
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-004 多行的选中/拖动/删除/改样式与二次编辑保留换行：选中框绘制用新 bbox；点第二行能命中；拖动/Delete/restyle 继续走既有 selected+move_object/remove/restyle 零新机制；进入再编辑回填原样含 \n 的内容（multiline 天然多行），确认走 ObjectList::set_text（一次=一条撤销、位置字号颜色不动、改成空白不动原件）；无头断言 三行件回填三行、改中间行生效、undo 退回原三行、文字工具'点旧字选中可拖/再点进编辑'那条判据不退化 | ice-translator | REQ-004, REQ-005
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-005 回归与形状核查同步：无文字对象时遮罩与现状逐像素相同；确认/复制/保存/贴图显示走同一 render 且行高算术不削掉最后一行；singleline 不再出现、split('\n') 在、text_layout 被落墨/命中/包围盒三处消费、grab_table_matches_the_users_ruling 等既有判据全保持；不新增 config 键、不新增依赖 crate；cargo test --workspace 全绿、clippy -D warnings、./sdd scan 过 | ice-translator | REQ-006, REQ-001, REQ-002, REQ-003, REQ-004, REQ-005
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-006 文档回写与证据一次性留档：docs/06 加 W-18.1..W-18.4 真机走查项与无头口径、docs/07 登记本包改判（回车语义从'落字'改判为'换行'、落字改由失焦承担；文字标注从单行扩到多行，命中/包围盒/二次编辑同步）；docs/ 在树指纹内，改完一次性重跑 check/record 全部 V-001..V-007 | ice-translator | REQ-001, REQ-002, REQ-003, REQ-004, REQ-005, REQ-006
  Code/Test: crates/ice-app/src/system/annotate.rs
