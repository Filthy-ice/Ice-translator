Change: CHG-022
Version: v0.1
Spec-Hash: 846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 单击判据合一并接上调用点（REQ-301，代码已随 eda5631 落地）：selection.rs:93 抽出唯一判据 counts_as_single_click（块≤24 点，或 ≤0.25 秒且块≤120 点，常数 :76/:83/:86 原样）；:100-101 直选判据 window_take_on_release＝唯一判据 ∧ wr.expand(48.0) 近窗（容差产出段唯一出处）；抬手调用点 :2638 从旧硬编码 held < 0.5 改为问该函数；还框一支 settle_tap:371 于 :381 问同一条判据。旧分叉可在 git show eda5631 的减行指认 | ice-translator | REQ-301
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-002 无头行为判据五组读数（REQ-302/303）：selection.rs:6972 a_deliberate_box_drag_is_never_taken_as_the_whole_window——①0.384秒/788.5点与0.30秒/300点不许吞成整窗（有意的框选交出框内画面）；②0.10秒/6点、0.90秒/20点仍整扇窗直选（2026-11-23 第一格不回归，判成单击仍可取窗）；③0.20秒/110点快甩仍直选、0.10秒/160点大块不许；④离窗48点外不直选；⑤同一笔在直选与还框两条路判得一样。2026-12-07 本机跑 1 passed / 0 failed | ice-translator | REQ-302, REQ-303
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-003 接线与字面量核查（REQ-301/304）：selection.rs:7023 the_window_take_asks_the_shared_click_criterion_at_release——用 implementation_lines（system/mod.rs:62，截掉 #[cfg(test)] 并滤注释行）钉四件事：产出段无 held < 0.5 字面量、expand(48.0) 出现次数=1、let box_side = next.rect.map_or(0.0 在（:2636，必须排在 settle_tap 改动 rect 之前量）、直选调用形状 window_take_on_release(held as f32, box_side, here, wr) 与还框 let tap = counts_as_single_click(held_sec, side) 都在。红的是接线不是数字。2026-12-07 本机跑 1 passed / 0 failed | ice-translator | REQ-301, REQ-304
  Code/Test: crates/ice-app/src/system/selection.rs, crates/ice-app/src/system/mod.rs
- [x] T-004 文档登记与真机走查核对（REQ-302/303/304，均已随 eda5631 在案）：docs/06-test-cases.md:356 走查格 W-6.12（三格判据＋旧判据读数＋两条无头判据名＋12-07 14:08 已认原话「可以了。没问题」）；真机旁证 /tmp/ice-1207j.log 06:07:55Z–06:08:18Z＝本机 14:07–14:08：直选两笔第 34/58 行（0.013/0.117 秒、块 0 点），框选五笔第 82/83、85、87、107/108、128/129 行（0.594～1.022 秒、块 710.9～1277.5 点）；0.384 秒那格真机未复现，诚实边界写入本包 spec 事实 8 | ice-translator | REQ-302, REQ-303, REQ-304
  Code/Test: docs/06-test-cases.md, features/CHG-022/spec.md
- [x] T-005 后补台账与证据链收口（REQ-301~304）：本包 features/CHG-022/ 四件（spec/design/tasks/traceability）＋plan-stamp/seal-plan/transition IMPLEMENTING；三条带 command 的验证逐条 ./sdd check 跑绿（V-001/V-002/V-003）；V-004 已按用户 12-07 14:08 当场验收 record（候选日志行经他看过后定稿，spec Q-003 已结）；全程不改 crates/、docs/ 与 CHG-021 文件，不自批、不 push | ice-translator | REQ-301, REQ-302, REQ-303, REQ-304
  Code/Test: features/CHG-022/spec.md, features/CHG-022/design.md, features/CHG-022/traceability.json, features/CHG-022/tasks.json
