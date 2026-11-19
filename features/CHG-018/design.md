Change: CHG-018
Version: v0.1
Spec-Hash: f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

# CHG-018 · Design

## 实现方案

- 仓库：`ice-translator`（分支 main，基线 `8260cd9`＝patch156 打字用所选颜色字号＋文字工具可拖自己）。
- 涉及文件（两处，全在遮罩侧）：
  - `crates/ice-app/src/system/selection.rs`：输入控件 `singleline`→`multiline`；回车键语义改判（输入开着时 Enter=插入换行，不再 commit）；三条失焦路径（点框外 / 切工具 / 对勾·复制·保存）保持"先 commit 再做原动作"，esc 保持取消不落字；输入框矩形随行数长高并夹在选区内。
  - `crates/ice-app/src/system/annotate.rs`：新增纯函数 `text_lines(text) -> Vec<&str>`（按 `\n` 切，空行保留）；`paint_shape` 的 `Shape::Text` 分支从"一次 stamp_line 一行"改成"逐行 stamp_line、y 每行推进 `line_height(font_size)`"；`hit_dist` 与 `bbox` 的 Text 分支同步用**同一个** `text_layout(...)` 算出 (宽, 高)，三处不许各算各的（这是本包最容易埋回归的地方）。
- 总原则：
  1. **一处排版定义**：`text_layout(text, font_size, metrics) -> (每行文本, 行高, 最宽行宽)` 一个纯函数，落墨、命中、包围盒、二次编辑回填四个消费点都读它——沿用本仓"合成只有一处定义"那条纪律的同族做法。
  2. **单行不许变样**：`text_lines` 对不含 `\n` 的串返回一行，`paint_shape` 那一行仍走原来同一条 `stamp_line` 调用、同一个 area 算法 ⇒ H1 逐像素可回归（停止条件 1）。
  3. **不动共享排版件**：`BlockPlan`/`PlannedLine`/`stamp_line` 本体不改，只是被多次调用（停止条件 2）。
  4. **不新增 config 键、不新增 crate**；行高用 `FileMetrics::line_height`（typeset.rs:95），字宽用 `text_width`（paint.rs:109）。
- 前置：patch156 已把"编辑器颜色字号读文字工具那一格"接好，本包改控件形态时不许退化（形状核查钉住）。

## REQ-001 实现与验证

- 实现：`keys` 那台状态机里 Enter 分支改成——输入开着 ⇒ 往 `text_input.1` 插入 `\n`（并置 `changed`，让 TextEdit 重画）；输入没开 ⇒ 与现状一致（确认遮罩）。失焦落字三条已有：按下落在 `input_rect` 外 ⇒ `commit_text_input`；药丸切工具 ⇒ 先 `commit_text_input`；对勾/复制/保存/固定热键 ⇒ 出口前 `commit_text_input`。esc 分支保持"清 `text_input`+`editing_text`、不落字、不退遮罩"。
- 验证：V-001 无头（Enter 不再触发 commit、commit 三条路径各落一次不双落、esc 不落字且对象列表不变、无输入时 Enter 仍确认）；V-006 形状核查（Enter 分支里不再出现 `commit_text_input`）；V-007 真机 W-18.1 回车手感与"切工具没丢字"。

## REQ-002 实现与验证

- 实现：`TextEdit::multiline(text)`＋`desired_rows` 随行数、`desired_width` 按最宽行算（夹在选区宽内）；外层 `Frame` 仍只有一层淡边（patch155 那条不许回潮）；`text_color`/`font` 继续取 `ts.cur()`。控件矩形 `area.response.rect` 仍交回 `input_rect` 供"点框外"判定——**框变高了，判定要跟着变**，否则点在第二行会被当成框外而误落字。
- 验证：V-001 无头（行数→高度单调增、`input_rect` 覆盖所有行）；V-007 真机 W-18.2（长行夹取、不压药丸、不出屏）。

## REQ-003 实现与验证

- 实现：`text_lines` 用 `split('\n')`（**不是** `lines()`，后者会吞掉尾部空行）；逐行 `stamp_line(img, area_of_row_i, line, font_size, Align::Left, color, metrics)`；行 i 的 y = `at.1 + i * line_height`；整体宽 = `max(text_width(line))`。空行也推进一行高。全空白/全换行 ⇒ `commit_text_input` 现有 trim 判空拦住不落。
- 验证：V-001 无头（单行逐像素 == 现状；"a\n\nb" 高度 = 3×行高；最宽行决定宽；全换行不落）；V-002 workspace 回归。

## REQ-004 实现与验证

- 实现：`hit_dist` 与 `bbox` 的 Text 分支改为调用同一个 `text_layout` 拿 (w, h)，再算 `dist_to_rect`；其余（选中框绘制、拖动、Delete、restyle）读的是 `selected`+既有 `move_object/remove/restyle`，**零新机制**。
- 验证：V-001 无头（点多行件第二行命中；顶优先仍按列表序；被擦过仍可选中那条不受影响）；V-007 真机 W-18.3（拖多行文字、Delete、改色）。

## REQ-005 实现与验证

- 实现：进入再编辑时回填 `text.clone()`（含 `\n`），控件已是 multiline ⇒ 天然多行显示；确认走 `ObjectList::set_text`（patch156 已有，一次＝一条撤销）。注意现有 `commit_text_input` 对 `editing` 分支的"改成空白就不动"规则要保持。
- 验证：V-001 无头（三行件进编辑回填三行、改中间一行内容后 set_text 生效、undo 退回原三行、改成空白不动原件）。

## REQ-006 实现与验证

- 实现：确认/复制/保存/贴图显示都走 `render` 与 `composite_into`，本包只改 `render` 内部 Text 排版 ⇒ 出口自动一致；唯一要盯的是**裁切底边**：`crop_selection` 用选区矩形，多行文字超出选区下缘时按既有语义被裁（不是 bug），但**行高算错导致最后一行被削半**才是 bug——用 V-001 的一条算术断言钉住。
- 验证：V-002/V-003/V-004/V-005/V-006（形状核查：`singleline` 不再出现、`split('\n')` 在、`text_layout` 被三处调用、判据表测试仍绿）＋V-007 真机回归（无文字时逐像素同、主界面不受影响）。

## 影响与回滚

- 影响面：`Shape::Text` 的 `text` 字段允许含 `\n`（对象列表内存态；侧车持久化 CHG-016 T-007 未做 ⇒ 零迁移负担）。回车语义变更是**用户可感知的改判**：以前回车落字，以后回车换行——落字改由失焦承担，这是用户 2026-11-19 明确要的。
- 回滚：三笔可逐笔 `git revert`（排版与命中 → 控件与按键 → 文档），每笔只碰遮罩。真机报缺陷按停止条件 4 单笔退回。
- 不改的东西：主界面正文排版与 `line_spacing` 配置、贴图编辑器、橡皮/撤销/控制点语义、config 结构、热键。

## 验证层次

- 本地无头：V-001（ice-app 定向：单行逐像素==现状、多行行高与最宽行算术、空行占位、全空白不落、点在第二行命中、再编辑保留换行与 undo、Enter 不 commit、三条失焦路径各落一次、esc 不落字、无输入时 Enter 仍确认）、V-002（workspace 全量）、V-003（clippy -D warnings）、V-004（cargo tree 零新增 crate 名＋config 键零新增）、V-005（./sdd scan）、V-006（形状 grep：`singleline` 消失、`split('\n')` 在、`text_layout` 三处消费、判据表测试仍绿）。
- 业务验收：V-007 / W-18.1–W-18.4 用户真机——①回车换行、切工具/点框外/按对勾都把字落下且不双落、esc 取消；②多行观感（行距、不自动折行、长行夹在屏内、输入框不压药丸）；③点在第二行能选中、能拖、能 Delete、能改样式；④再编辑保留换行、undo 退回；⑤单行文字与以前一模一样。观感与手感只有用户眼睛能判。
- 无沙箱/生产操作；不 push（待批队列纪律）。
