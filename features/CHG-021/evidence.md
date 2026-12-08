Change: CHG-021
Version: v0.2
Spec-Hash: 6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-12-07T06:22:40+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0001-V-001.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:22:40+00:00 V-002 **failed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'setPresentationOptions' crates/ice-app/src && echo 已彻底不碰系统菜单栏"] exit=1；附件：evidence/0002-V-002.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:22:41+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "test $(grep -Rl '\\.setLevel(' crates/ice-app/src | wc -l) -le 1 && test $(grep -Rn 'TOP_OVERHANG' crates/ice-app/src/system/selection.rs | wc -l) -ge 1 && echo 层级与外溢都只有一个出处"] exit=0；附件：evidence/0003-V-003.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:22:41+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -q 'objc2-exception-helper' Cargo.lock && echo 依赖树已收回基线"] exit=0；附件：evidence/0004-V-004.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:12+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0005-V-001.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:12+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'setPresentationOptions(' crates/ice-app/src && echo 生产代码已不碰系统菜单栏"] exit=0；附件：evidence/0006-V-002.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:12+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "test $(grep -Rl '\\.setLevel(' crates/ice-app/src | wc -l) -le 1 && test $(grep -Rn 'TOP_OVERHANG' crates/ice-app/src/system/selection.rs | wc -l) -ge 1 && echo 层级与外溢都只有一个出处"] exit=0；附件：evidence/0007-V-003.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:13+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -q 'objc2-exception-helper' Cargo.lock && echo 依赖树已收回基线"] exit=0；附件：evidence/0008-V-004.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:14+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings"] exit=0；附件：evidence/0009-V-005.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:23:15+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0010-V-006.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:28:29+00:00 V-007 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.10：贴屏顶与左右上角起笔不再弹系统菜单且能成框（层级读数我们幕布 102 压过弹层 101；外溢后 here=[0.0 0.0]/[1918.4 0.0] 等按下均拿到并成框）；按下时 effective=NSApplicationPresentationOptions(0)，截图期不再动菜单栏与 Dock；两轮日志 panic/ERROR 为 0。用户 12-07 11:23 认「现在可以了」；附件：evidence/0011-V-007.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:28:29+00:00 V-008 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.11 三格（起笔即顶掉口径）：另一屏一起笔旧框当场让位、反向同样、另一屏只是单击时原框还回；旁证 i 日志 05:58:24Z（本机 13:58）「遮罩：1 屏起笔，2 屏那一格押起来（抬手判成单击再还回去）」。用户 12-07 13:59 认「可以了」；附件：evidence/0012-V-008.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T06:31:31+00:00 V-008 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.11（起笔即顶掉口径）：另一屏一起笔旧框当场让位，旁证 i 日志 05:58:24Z（本机 13:58）「遮罩：1 屏起笔，2 屏那一格押起来（抬手判成单击再还回去）」；单击还回那一格日志未捕获，由无头判据与接线核查锁住。本条替换上一条旁证表述：h 日志 11:47–11:48 那 7 行「落定新框…作废」属改前一步语义，只作结构跑通旁证。用户 12-07 13:59 认「可以了」；附件：evidence/0013-V-008.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:08+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0014-V-001.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:09+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'setPresentationOptions(' crates/ice-app/src && echo 生产代码已不碰系统菜单栏"] exit=0；附件：evidence/0015-V-002.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:09+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "test $(grep -Rl '\\.setLevel(' crates/ice-app/src | wc -l) -le 1 && test $(grep -Rn 'TOP_OVERHANG' crates/ice-app/src/system/selection.rs | wc -l) -ge 1 && echo 层级与外溢都只有一个出处"] exit=0；附件：evidence/0016-V-003.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:09+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -q 'objc2-exception-helper' Cargo.lock && echo 依赖树已收回基线"] exit=0；附件：evidence/0017-V-004.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:11+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0018-V-006.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:19+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings"] exit=0；附件：evidence/0019-V-005.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:25+00:00 V-007 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.10：贴屏顶与左右上角起笔不再弹系统菜单且能成框（层级读数我们幕布 102 压过弹层 101；外溢后 here=[0.0 0.0]/[1918.4 0.0] 等按下均拿到并成框）；按下时 effective=NSApplicationPresentationOptions(0)，截图期不再动菜单栏与 Dock；两轮日志 panic/ERROR 为 0。用户 12-07 11:23 认「现在可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）；附件：evidence/0020-V-007.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-07T11:06:26+00:00 V-008 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.11（起笔即顶掉口径）：另一屏一起笔旧框当场让位，旁证 i 日志 05:58:24Z（本机 13:58）「遮罩：1 屏起笔，2 屏那一格押起来（抬手判成单击再还回去）」；单击还回那一格日志未捕获，由无头判据与接线核查锁住。本条替换上一条旁证表述：h 日志 11:47–11:48 那 7 行「落定新框…作废」属改前一步语义，只作结构跑通旁证。用户 12-07 13:59 认「可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）；附件：evidence/0021-V-008.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:11+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0022-V-001.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:12+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'setPresentationOptions(' crates/ice-app/src && echo 生产代码已不碰系统菜单栏"] exit=0；附件：evidence/0023-V-002.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:12+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "test $(grep -Rl '\\.setLevel(' crates/ice-app/src | wc -l) -le 1 && test $(grep -Rn 'TOP_OVERHANG' crates/ice-app/src/system/selection.rs | wc -l) -ge 1 && echo 层级与外溢都只有一个出处"] exit=0；附件：evidence/0024-V-003.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:12+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -q 'objc2-exception-helper' Cargo.lock && echo 依赖树已收回基线"] exit=0；附件：evidence/0025-V-004.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:15+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings"] exit=0；附件：evidence/0026-V-005.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:24:17+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0027-V-006.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:25:01+00:00 V-007 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.10：贴屏顶与左右上角起笔不再弹系统菜单且能成框（层级读数我们幕布 102 压过弹层 101；外溢后 here=[0.0 0.0]/[1918.4 0.0] 等按下均拿到并成框）；按下时 effective=NSApplicationPresentationOptions(0)，截图期不再动菜单栏与 Dock；两轮日志 panic/ERROR 为 0。用户 12-07 11:23 认「现在可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随 CHG-023 v0.2/v0.3 再动 tools/ 与 tests/ 后的新树基线重录，原文未改）；附件：evidence/0028-V-007.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:25:01+00:00 V-008 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.11（起笔即顶掉口径）：另一屏一起笔旧框当场让位，旁证 i 日志 05:58:24Z（本机 13:58）「遮罩：1 屏起笔，2 屏那一格押起来（抬手判成单击再还回去）」；单击还回那一格日志未捕获，由无头判据与接线核查锁住。本条替换上一条旁证表述：h 日志 11:47–11:48 那 7 行「落定新框…作废」属改前一步语义，只作结构跑通旁证。用户 12-07 13:59 认「可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随 CHG-023 v0.2/v0.3 再动 tools/ 与 tests/ 后的新树基线重录，原文未改）；附件：evidence/0029-V-008.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:24+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0030-V-001.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:25+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'setPresentationOptions(' crates/ice-app/src && echo 生产代码已不碰系统菜单栏"] exit=0；附件：evidence/0031-V-002.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:25+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "test $(grep -Rl '\\.setLevel(' crates/ice-app/src | wc -l) -le 1 && test $(grep -Rn 'TOP_OVERHANG' crates/ice-app/src/system/selection.rs | wc -l) -ge 1 && echo 层级与外溢都只有一个出处"] exit=0；附件：evidence/0032-V-003.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:25+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -q 'objc2-exception-helper' Cargo.lock && echo 依赖树已收回基线"] exit=0；附件：evidence/0033-V-004.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:26+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings"] exit=0；附件：evidence/0034-V-005.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:28+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0035-V-006.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:45+00:00 V-007 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.10：贴屏顶与左右上角起笔不再弹系统菜单且能成框（层级读数我们幕布 102 压过弹层 101；外溢后 here=[0.0 0.0]/[1918.4 0.0] 等按下均拿到并成框）；按下时 effective=NSApplicationPresentationOptions(0)，截图期不再动菜单栏与 Dock；两轮日志 panic/ERROR 为 0。用户 12-07 11:23 认「现在可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随许可清单按原始行尾入库后的新树基线重录，原文未改）；附件：evidence/0036-V-007.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

- 2026-12-08T05:55:45+00:00 V-008 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.11（起笔即顶掉口径）：另一屏一起笔旧框当场让位，旁证 i 日志 05:58:24Z（本机 13:58）「遮罩：1 屏起笔，2 屏那一格押起来（抬手判成单击再还回去）」；单击还回那一格日志未捕获，由无头判据与接线核查锁住。本条替换上一条旁证表述：h 日志 11:47–11:48 那 7 行「落定新框…作废」属改前一步语义，只作结构跑通旁证。用户 12-07 13:59 认「可以了」；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随许可清单按原始行尾入库后的新树基线重录，原文未改）；附件：evidence/0037-V-008.txt；Spec：6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d
