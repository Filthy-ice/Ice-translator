Change: CHG-020
Version: v0.1
Spec-Hash: c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 打包脚本 tools/package_app.py：三步（读根 Cargo.toml 的 [workspace.package] version → 铺 Contents/{MacOS,Info.plist} → codesign --force --sign - --identifier 收尾，签名必须最后做）；默认吃 target/release/ice-translator、默认出 dist/IceTranslator.app，可 --bin/--out 覆盖；幂等＝先删上一份再建，旧二进制混在新壳里是最难查的故障；BUNDLE_ID 只允许模块级一处常数，CFBundleVersion 固定 1 并注释为什么是 1；.gitignore 补 dist/ | ice-translator | REQ-001, REQ-002, REQ-003
  Code/Test: tools/package_app.py, .gitignore
- [x] T-002 capture.rs 的 Outcome::explain() 只改 Failure::NoPermission 那一支文案：面板名改成这台系统真叫的「录屏与系统录音」、说清只有从打包产物启动才有那一行可勾、说清这项权限系统不弹框只能自己打开、保留要不要重开；三类失败共用一句的既有原则不动。补一条此前不存在的断言：新句必须含面板名与打包前提，且不许含'点一下/自动弹框/申请'这类做不到的承诺 | ice-translator | REQ-005
  Code/Test: crates/ice-app/src/system/capture.rs, crates/ice-app/src/app.rs
- [x] T-003 形状核查（走 include_str! 那一族，annotate.rs:2645/pill.rs:585 同路数）：把 tools/package_app.py 源码读进来断言四件——bundle id 恰出现一次、脚本里不许出现版本字面量、CFBundleVersion 那一行带着为什么是 1 的注释、脚本里不许出现 tccutil（把 REQ-006 的'不自动改用户隐私设置'变成机器挡得住的断言，而不是只写在文档里） | ice-translator | REQ-002, REQ-003, REQ-006
  Code/Test: crates/ice-app/src/system/capture.rs, tools/package_app.py
- [x] T-004 文档回写：docs/05 应用形态那行补全（怎么起、放哪都行但别放 /tmp——面板会列不出、以及从终端直接跑产物里的裸二进制会退回蹭宿主形态不是产品用法）；docs/06 加 W-20.1..W-20.3 真机走查格与无头口径；docs/07 登记 CHG-020 立项、四条实测事实、以及 CHG-019 的 W-19.2 移交本包（revise 走 CHG-019 自己的包，不在这里替他改判） | ice-translator | REQ-001, REQ-004, REQ-006, REQ-007
  Code/Test: docs/05-dev-guide.md, docs/06-test-cases.md
- [ ] T-005 真机三格与证据一次性留档：W-20.1 打包产物起来后「录屏与系统录音」里出现 IceTranslator；W-20.2 关掉那一行触发截图，出的是改准那句且不反复弹任何东西；W-20.3 打开后热键进遮罩、拖框、标注八工具、贴图、托盘、设置读写这一串照常。三格全过才把 V-003 记 passed，没结论只记 observed | ice-translator | REQ-004, REQ-005, REQ-007, REQ-008
