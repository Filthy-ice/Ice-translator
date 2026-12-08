Change: CHG-022
Version: v0.1
Spec-Hash: 846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-12-07T06:42:19+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0001-V-001.txt；Spec：93a769d7b4df6ac650a16be42c25500134a2225c2b21274b45b27679383f50da

- 2026-12-07T06:42:19+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0002-V-002.txt；Spec：93a769d7b4df6ac650a16be42c25500134a2225c2b21274b45b27679383f50da

- 2026-12-07T06:42:20+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0003-V-003.txt；Spec：93a769d7b4df6ac650a16be42c25500134a2225c2b21274b45b27679383f50da

- 2026-12-07T06:43:28+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0004-V-001.txt；Spec：80fd90a68ae6d7d9439ce5eb7ed29ae127d35062af1f615dca82b49e5fe100bd

- 2026-12-07T06:43:29+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0005-V-002.txt；Spec：80fd90a68ae6d7d9439ce5eb7ed29ae127d35062af1f615dca82b49e5fe100bd

- 2026-12-07T06:43:29+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0006-V-003.txt；Spec：80fd90a68ae6d7d9439ce5eb7ed29ae127d35062af1f615dca82b49e5fe100bd

- 2026-12-07T06:47:03+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0007-V-001.txt；Spec：42b94da5a6942748a3feedcae8e4ff1ecd0077af490f74aa9487f3d52b6885e5

- 2026-12-07T06:47:06+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0008-V-002.txt；Spec：42b94da5a6942748a3feedcae8e4ff1ecd0077af490f74aa9487f3d52b6885e5

- 2026-12-07T06:47:06+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0009-V-003.txt；Spec：42b94da5a6942748a3feedcae8e4ff1ecd0077af490f74aa9487f3d52b6885e5

- 2026-12-07T06:47:33+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.12 三格（本机 12-07 14:07–14:08，/tmp/ice-1207j.log）：啪一下 0.013／0.117 秒、块 0 点仍整扇窗直选；利落拖出 0.594～1.022 秒、块 710.9～1277.5 点五笔全部判成框选、交出的是拖出的那块。用户 14:08 逐字认「可以了。没问题」，已登记在 docs/06-test-cases.md:356。边界：缺陷时代 0.384 秒那一格本轮未复现，由无头判据 selection.rs:6978 与接线核查锁住，不写成用户复现过；附件：evidence/0010-V-004.txt；Spec：42b94da5a6942748a3feedcae8e4ff1ecd0077af490f74aa9487f3d52b6885e5

- 2026-12-07T08:06:58+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0011-V-001.txt；Spec：cec44644012abe65c5be23c5f4f76cd42385c0506a582dcb41ce9de70bc5bf0e

- 2026-12-07T08:06:59+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0012-V-002.txt；Spec：cec44644012abe65c5be23c5f4f76cd42385c0506a582dcb41ce9de70bc5bf0e

- 2026-12-07T08:06:59+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0013-V-003.txt；Spec：cec44644012abe65c5be23c5f4f76cd42385c0506a582dcb41ce9de70bc5bf0e

- 2026-12-07T08:07:03+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  真机 W-6.12 三格（本机 12-07 14:07–14:08，/tmp/ice-1207j.log）：啪一下 0.013／0.117 秒、块 0 点仍整扇窗直选；利落拖出 0.594～1.022 秒、块 710.9～1277.5 点五笔全部判成框选、交出的是拖出的那块。用户 14:08 逐字认「可以了。没问题」，已登记在 docs/06-test-cases.md:356。边界：缺陷时代 0.384 秒那一格本轮未复现，由无头判据 selection.rs:6978 与接线核查锁住，不写成用户复现过。随 12-08 重批在新基线下重录；附件：evidence/0014-V-004.txt；Spec：cec44644012abe65c5be23c5f4f76cd42385c0506a582dcb41ce9de70bc5bf0e

- 2026-12-07T08:09:53+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0015-V-001.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T08:09:53+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0016-V-002.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T08:09:53+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0017-V-003.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T08:10:00+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-07 14:08 逐字验收「可以了。没问题」，走查格 W-6.12 已登记 docs/06-test-cases.md:356；随本次勘误重批在新基线下重录（日志行未改）；附件：evidence/0018-V-004.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T11:05:45+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0019-V-001.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T11:05:46+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0020-V-002.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T11:05:46+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0021-V-003.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-07T11:05:56+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-07 14:08 逐字验收「可以了。没问题」，走查格 W-6.12 已登记 docs/06-test-cases.md:356；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）；附件：evidence/0022-V-004.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:24:17+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0023-V-001.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:24:18+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0024-V-002.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:24:18+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0025-V-003.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:25:01+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-07 14:08 逐字验收「可以了。没问题」，走查格 W-6.12 已登记 docs/06-test-cases.md:356；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随 CHG-023 v0.2/v0.3 再动 tools/ 与 tests/ 后的新树基线重录，原文未改）；附件：evidence/0026-V-004.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:55:29+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::a_deliberate_box_drag_is_never_taken_as_the_whole_window -- --exact"] exit=0；附件：evidence/0027-V-001.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:55:29+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test -p ice-app --bins system::selection::tests::the_window_take_asks_the_shared_click_criterion_at_release -- --exact"] exit=0；附件：evidence/0028-V-002.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:55:30+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "! grep -Rn 'held < 0.5' crates/ice-app/src | grep -v 'body.contains' && echo 单击判据已合一"] exit=0；附件：evidence/0029-V-003.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56

- 2026-12-08T05:55:45+00:00 V-004 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-07 14:08 逐字验收「可以了。没问题」，走查格 W-6.12 已登记 docs/06-test-cases.md:356；随 CHG-023 扩大扫描范围后的新树基线重录（日志行未改）（随许可清单按原始行尾入库后的新树基线重录，原文未改）；附件：evidence/0030-V-004.txt；Spec：846fa2f9c2c230e527797708d2e0f244b8973baaad485bde557029efc8c2dc56
