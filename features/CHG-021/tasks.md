Change: CHG-021
Version: v0.2
Spec-Hash: 6e18735beb656099a416bd0df2a2ba453c7fdd0f988838e40a6f2db292ec985d

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 遮罩抬到系统弹层之上、截图期不动系统（REQ-201）：cover.rs:219 cover_level() 25→102 并删除临时开关 ICE_COVER_LEVEL；整段删除表现选项那条路（pump_chrome/chrome_action/ChromeAction/ACTIVE+FAILED/suppressed_options/describe_exception）；app.rs:2443 那次每帧调用随之去掉；Cargo.toml:61-67 objc2 退回不带 exception feature（Cargo.lock 少 objc2-exception-helper）。判据 the_mask_outranks_the_system_menu_popup_layer 与 the_mask_never_touches_the_system_chrome。（代码已落工作树，待批准后收口） | ice-translator | REQ-201
  Code/Test: crates/ice-app/src/system/cover.rs, crates/ice-app/src/app.rs, crates/ice-app/Cargo.toml, Cargo.lock
- [x] T-002 幕布只向顶边外溢、换算处处内缩同一量（REQ-202）：cover.rs 新增 TOP_OVERHANG=10.0 与 overhang()，cover_display:66 请求放大后的矩形（AppKit 原点左下⇒只加高度、origin.y 不动）；selection.rs:2104 pad、2136/2143 field 与 ann_field 原点内缩、2149 here 减 pad、2169 压暗改铺 field.bounds、2092 子窗 with_inner_size 带同一截、1004 uv_of 加第三参 at 并减 pad（三处调用 2180/2191/2228 传 pad）。新判据 the_mask_grows_upward_only 与 the_field_insets_by_the_same_overhang；既有 uv 用例（6005~6047）跟着第三参改判。（代码已落工作树） | ice-translator | REQ-202
  Code/Test: crates/ice-app/src/system/cover.rs, crates/ice-app/src/system/selection.rs
- [x] T-003 一轮只留一个选框，时机与同屏一致（REQ-203，v0.2 改口）：selection.rs 新增 boxed_screen:1162／claim_box:1178／hand_over_box:1205／give_back_box:1242／drop_held_box:1261（一格 Option<u8> 按轮号 keyed，另一格押进 handover_key:1169 那一格）。起笔那一支 hand_over_box 排在 next.press **之前**（2599 与 2601），手上有框时不押（那是同屏拖角／挪框）；抬手分两岔：真落成框 ⇒ claim_box:2667＋drop_held_box:2668，判成单击／没拖出框 ⇒ give_back_box:2670 **原样还回去**（含归属）。egui 的 IdTypeMap::remove 只回 ()，要先 get_temp 再 remove。wake_mask 点名叫醒那一扇（子窗不会自己醒，D-36 同族）；三块屏以上照样成立。判据三条：a_new_box_on_the_other_screen_voids_the_old_one（归属格）、the_other_screen_gives_up_its_box_at_press_and_gets_it_back_on_a_tap（起笔让出＋单击还回，验过能红）、the_press_takeover_and_the_release_give_back_are_wired_into_the_gesture（接线核查）。D-45 那道 any_selection 闸不动。 | ice-translator | REQ-203
  Code/Test: crates/ice-app/src/system/selection.rs
- [x] T-004 文档登记（REQ-204）：docs/05-dev-guide.md:299 那行 D-54 按 12-07 定案改写（层级 24/25/101、顶行归菜单栏事件区、外溢 10 点、不再动系统）；docs/06-test-cases.md:354 W-6.10 改判（前四轮判据作废）＋新增 W-6.11（跨屏一轮一框三格，押而不还/挂回抬手各有各的红）。docs/07 不新开行：那张「变更登记」表最后一行停在 11-30，12 月这几笔的账按待批队列 README 走（本包＝README ## 233）。包内写明本包改口 CHG-010 spec.md:51 那句 setLevel(NSMainMenuWindowLevel+1) | ice-translator | REQ-204
  Code/Test: docs/05-dev-guide.md, docs/06-test-cases.md, features/CHG-021/spec.md
- [x] T-005 真机取证（REQ-201/202/203，只有用户本人按键能证）：W-6.10 改判那五句＋W-6.11 三格。已由他 12-07 走过：11:23「现在可以了」（顶边外溢那轮，/tmp/ice-1207g.log 03:22:02Z～03:22:09Z＝本机 11:22 三处贴边起笔全部拿到按下并成框）；13:59「可以了」（跨屏那轮，/tmp/ice-1207i.log 05:58:24Z＝本机 13:58 的 遮罩：1 屏起笔，2 屏那一格押起来）。合成按键唤不醒 Carbon 热键（事实 7），日志只作旁证不许冒充 | ice-translator | REQ-201, REQ-202, REQ-203
  Code/Test: docs/06-test-cases.md, features/CHG-021/tasks.md
- [x] T-006 交付与外泄三关（REQ-204）：重打包重启（cargo build --release -p ice-app → tools/package_app.py 证书签名）后，commit ＋ 同编号 233.patch ＋ 待批队列 README 一节（中性措辞，D-54 第六轮与 D-58 一并写）；跑 ./sdd scan、python3 -B tools/check_staged.py、git grep／git log --all／blob 三关扫描；本包不自批、不 push。CHG-010 V-005 过期证据的重录（./sdd record）单独等授权 | ice-translator | REQ-204
  Code/Test: project/STATE.md, features/CHG-021/change.json
