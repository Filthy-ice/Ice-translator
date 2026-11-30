Change: CHG-020
Version: v0.2
Spec-Hash: ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 打包脚本 tools/package_app.py：三步（读根 Cargo.toml 的 [workspace.package] version → 铺 Contents/{MacOS,Info.plist} → codesign --force --sign - --identifier 收尾，签名必须最后做）；默认吃 target/release/ice-translator、默认出 dist/IceTranslator.app，可 --bin/--out 覆盖；幂等＝先删上一份再建，旧二进制混在新壳里是最难查的故障；BUNDLE_ID 只允许模块级一处常数，CFBundleVersion 固定 1 并注释为什么是 1；.gitignore 补 dist/ | ice-translator | REQ-001, REQ-002, REQ-003
  Code/Test: tools/package_app.py, .gitignore
- [x] T-002 capture.rs 的 Outcome::explain() 只改 Failure::NoPermission 那一支文案：面板名改成这台系统真叫的「录屏与系统录音」、说清只有从打包产物启动才有那一行可勾、说清这项权限系统不弹框只能自己打开、保留要不要重开；三类失败共用一句的既有原则不动。补一条此前不存在的断言：新句必须含面板名与打包前提，且不许含'点一下/自动弹框/申请'这类做不到的承诺 | ice-translator | REQ-005
  Code/Test: crates/ice-app/src/system/capture.rs, crates/ice-app/src/app.rs
- [x] T-003 形状核查（走 include_str! 那一族，annotate.rs:2645/pill.rs:585 同路数）：把 tools/package_app.py 源码读进来断言四件——bundle id 恰出现一次、脚本里不许出现版本字面量、CFBundleVersion 那一行带着为什么是 1 的注释、脚本里不许出现 tccutil（把 REQ-006 的'不自动改用户隐私设置'变成机器挡得住的断言，而不是只写在文档里） | ice-translator | REQ-002, REQ-003, REQ-006
  Code/Test: crates/ice-app/src/system/capture.rs, tools/package_app.py
- [x] T-004 文档回写：docs/05 应用形态那行补全（怎么起、放哪都行但别放 /tmp——面板会列不出、以及从终端直接跑产物里的裸二进制会退回蹭宿主形态不是产品用法）；docs/06 加 W-20.1..W-20.3 真机走查格与无头口径；docs/07 登记 CHG-020 立项、四条实测事实、以及 CHG-019 的 W-19.2 移交本包（revise 走 CHG-019 自己的包，不在这里替他改判） | ice-translator | REQ-001, REQ-004, REQ-006, REQ-007
  Code/Test: docs/05-dev-guide.md, docs/06-test-cases.md
- [ ] T-005 真机五格与证据一次性留档：W-20.1 打包产物起来后「录屏与系统录音」里出现 IceTranslator；W-20.2 关掉那一行触发截图，出的是改准那句且不反复弹任何东西；W-20.3 打开后热键进遮罩、拖框、标注八工具、贴图、托盘、设置读写这一串照常；W-20.4 换成证书签的壳 open 起来仍截得到图（假设 H4 只在真机闭合）；W-20.5 再重打包一次、不 tccutil 也不重勾，仍截得到——这一格才是'A 方案治本'的验收。前两格与后两格之间要先由用户自己敲那一次 reset 把 adhoc 旧记录清掉。全过才把 V-003/V-005 记 passed，没结论只记 observed | ice-translator | REQ-004, REQ-005, REQ-007, REQ-008, REQ-009
- [x] T-006 v0.2 治本：新增 tools/setup_local_signing.sh 建本机自签代码签名身份（openssl 现生成 CA:TRUE + codeSigning → 证书与私钥一起走 pkcs12 进登录钥匙串、-T 只放行 codesign、add-trusted-cert 只信代码签名域；已存在就退出不重复建、只有证书没私钥的半截状态先删证书重做、临时目录 trap 退出即删、口令是这次现编的随机值且 env 传递不落盘；撤销一句 security delete-identity 写在头部注释由用户自己敲）；package_app.py 的 signing_identity() 先查 find-identity，查不到才用 adhoc 并打印建身份的指路，用证书签时补 --timestamp=none，verify() 回读 codesign -d -r-，请求的是证书而读回没有 certificate leaf 就当场 sys.exit；capture.rs 的形状断言补三条：脚本必须回读 DR、查不到身份必须指路怎么建、setup_local_signing.sh 里整份不许出现 tccutil | ice-translator | REQ-009, REQ-010
  Code/Test: tools/setup_local_signing.sh, tools/package_app.py, crates/ice-app/src/system/capture.rs
