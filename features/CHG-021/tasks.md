Change: CHG-021
Version: v0.1
Spec-Hash: f19c98d1b33238d04085f223d7170c58d8f6db20d2af1204dd9e36f2dc7fba8d

# Tasks（由 tasks.json 生成，勿直接修改）
- [ ] T-001 遮罩抬到系统弹层之上、截图期不动系统（REQ-201）：cover.rs:219 cover_level() 25→102 并删除临时开关 ICE_COVER_LEVEL；整段删除表现选项那条路（pump_chrome/chrome_action/ChromeAction/ACTIVE+FAILED/suppressed_options/describe_exception）；app.rs:2443 那次每帧调用随之去掉；Cargo.toml:61-67 objc2 退回不带 exception feature（Cargo.lock 少 objc2-exception-helper）。判据 the_mask_outranks_the_system_menu_popup_layer 与 the_mask_never_touches_the_system_chrome。（代码已落工作树，待批准后收口） | ice-translator | REQ-201
  Code/Test: crates/ice-app/src/system/cover.rs:219, crates/ice-app/src/app.rs:2443, crates/ice-app/Cargo.toml:61
- [ ] T-002 幕布只向顶边外溢、换算处处内缩同一量（REQ-202）：cover.rs 新增 TOP_OVERHANG=10.0 与 overhang()，cover_display:66 请求放大后的矩形（AppKit 原点左下⇒只加高度、origin.y 不动）；selection.rs:2104 pad、2136/2143 field 与 ann_field 原点内缩、2149 here 减 pad、2169 压暗改铺 field.bounds、2092 子窗 with_inner_size 带同一截、1004 uv_of 加第三参 at 并减 pad（三处调用 2180/2191/2228 传 pad）。新判据 the_mask_grows_upward_only 与 the_field_insets_by_the_same_overhang；既有 uv 用例（6005~6047）跟着第三参改判。（代码已落工作树） | ice-translator | REQ-202
  Code/Test: crates/ice-app/src/system/cover.rs:235, crates/ice-app/src/system/cover.rs:239, crates/ice-app/src/system/selection.rs:2104, crates/ice-app/src/system/selection.rs:1004
- [ ] T-003 一轮只留一个选框（REQ-203）：selection.rs 新增 boxed_screen:1144 与 claim_box:1156（一格 Option<u8>，按轮号 keyed），调用点 2567 挂在抬手且 settle_tap 判成框选之后（!tap && rect.is_some()）；认领时 remove 另一块屏那一格并 wake_mask 点名重画（子窗不互相醒，D-36 同族）；日志「遮罩：N 屏落定新框，M 屏那一格作废（一轮只留一个框）」。新判据 a_new_box_on_the_other_screen_voids_the_old_one（已验能红：拿掉 remove 立刻失败）。D-45 那道 any_selection 闸不动。（代码已落工作树） | ice-translator | REQ-203
  Code/Test: crates/ice-app/src/system/selection.rs:1144, crates/ice-app/src/system/selection.rs:1156, crates/ice-app/src/system/selection.rs:2567
- [ ] T-004 文档登记（REQ-204）：docs/05-dev-guide.md:299 那行 D-54 按 12-07 定案改写（层级图 24/25/101、顶行归菜单栏事件区、外溢 10 点、不再动系统）；docs/06-test-cases.md:354 W-6.10 改判（不弹菜单＋贴最上沿出框＋画面与框对齐＋遮罩期 Dock 不再收放）并新增 W-6.11（跨屏一轮一框三格）；docs/07-acceptance.md 加一行缺陷账（D-54 定案含前四版走过的错路、D-58 新登），并写明本包改口 CHG-010 spec.md:51 那句 setLevel(NSMainMenuWindowLevel+1) | ice-translator | REQ-204
- [ ] T-005 真机取证（REQ-201/202/203，只有用户本人按键能证）：W-6.10 四句＋W-6.11 三格。读 /tmp/ice-1207h.log 那行「落定新框／那一格作废」作旁证，观感与「顶行起笔出不出框」以他的眼睛和手为准；合成按键唤不醒 Carbon 热键（事实 7），不许自测冒充 | ice-translator | REQ-201, REQ-202, REQ-203
- [ ] T-006 交付与外泄三关（REQ-204）：重打包重启（cargo build --release -p ice-app → tools/package_app.py 证书签名）后，commit ＋ 同编号 233.patch ＋ 待批队列 README 一节（中性措辞，D-54 第六轮与 D-58 一并写）；跑 ./sdd scan、python3 -B tools/check_staged.py、git grep／git log --all／blob 三关扫描；本包不自批、不 push。CHG-010 V-005 过期证据的重录（./sdd record）单独等授权 | ice-translator | REQ-204
