Change: CHG-020
Version: v0.1
Spec-Hash: c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

# CHG-020 · Design

## 实现方案

基线 `347fb39`（main）。四件东西，只有一件碰产品代码：

| 位置 | 动作 |
|---|---|
| `tools/package_app.py` | 新增：把已编好的二进制装进 `.app` 壳并 adhoc 签名 |
| `.gitignore` | 新增 `dist/`：产物不入库（仓里已有同类先例——`/assets/samples/` 因含真图永不入库） |
| `crates/ice-app/src/system/capture.rs` | 改 `Outcome::explain()` 的 `Failure::NoPermission` 那一支文案（产品代码只动这一处） |
| `docs/05`、`docs/06`、`docs/07` | 用法、救济、走查格与改判登记 |

不新增依赖、不动 `Cargo.toml` 的依赖面、不改任何运行时逻辑。设计里最要紧的一条是**幂等**：脚本重复跑必须先删掉上一份产物再建，旧二进制混在新壳里是这类脚本最难查的故障模式。

## REQ-001 实现与验证

`python3 tools/package_app.py [--bin <路径>] [--out <目录>]`，默认吃 `target/release/ice-translator`、默认出到 `dist/IceTranslator.app`。三步：

1. **读版本**：从仓库根 `Cargo.toml` 的 `[workspace.package]` 段取 `version`（现 `0.1.0`）。解析而不是正则全文搜——根文件里 `[workspace.dependencies]` 段同样有 `version = "…"` 字样，全文搜会抓到别人的版本。
2. **铺结构**：`Contents/MacOS/ice-translator`（拷贝，保留可执行位）＋ `Contents/Info.plist`（`plutil` 不参与，直接写 XML，键固定十项）。
3. **签**：`codesign --force --sign - --identifier <BUNDLE_ID> <产物>`。签名必须是最后一步——先签后改文件等于白签。

验证：`V-002` 本地跑一次脚本，核产物存在、`codesign -dv` 里 `Identifier` 等于那个串、`Info.plist` 的 `CFBundleShortVersionString` 等于 Cargo 的版本。`open` 起不起来的判定留给真机（`V-003`）。

## REQ-002/003 实现与验证

`BUNDLE_ID = "com.Filthy-ice.IceTranslator"` 在脚本里只出现一次（模块级常数），`CFBundleVersion` 写死 `"1"` 并带一行注释说明为什么是 1（Q-001：本包只管身份，发布节奏挂 P8）。

这两条用**形状核查**钉，走仓里既有的 `include_str!` 路数（`annotate.rs:2645`、`pill.rs:585` 那一族）：Rust 测试把脚本源码读进来断言——bundle id 恰出现一次、脚本里不许出现 `"0.1.0"` 这种版本字面量、不许出现 `tccutil`。最后一句是把 REQ-006 的"不自动改用户隐私设置"变成机器能挡的断言，而不是只写在文档里。

## REQ-005 文案与验证

现文案两处错（今晚实测）：面板名在这台 macOS 上叫**「录屏与系统录音」**而不是"屏幕录制"；"勾上本应用"在裸跑形态下列表里没有那一行。改成一句同时说清三件事：去哪儿、只有从打包产物启动才有这一行、这项权限系统不弹框只能自己打开，改完要不要重开。

`explain()` 的三类失败共用一句是既有口径（`capture.rs:102-104` 的注释），本包不动那条原则，只改 `NoPermission` 一支的字符串。改前没有任何测试断言过这句话（搜"勾上本应用"只命中源码本身），所以这次**补一条断言**：新句必须含面板名、必须含"打包"这个前提、不许含"点一下/自动弹框/申请"这类我们做不到的承诺。

## REQ-006 与 REQ-008 的落点

REQ-006（重打包导致授权失效时的口径）**没有产品代码**，落点是两处：`docs/05` 写清救济命令与为什么需要它；`T-003` 的形状核查把"脚本与应用都不许调用 `tccutil`"变成断言——这条如果不钉住，将来某个好心的"自动修复"会把它加进脚本，而那是改用户的隐私设置。`V-001` 覆盖它，因为那条断言就跑在 `cargo test` 里。

REQ-008（停止条件）不是"做点什么"，是"什么情况下判定本包失败并退回评审"：**打包产物出现在列表里、关掉那一行后应用仍拿得到画面**。这条只能由真机走查触发，所以挂在 `T-005` 与 `V-003` 上——走查那一格的人同时就是停止条件的判定人，不需要另设检查。命中时不许写变通代码，直接记 `SPEC_DEVIATION` 退回。

## REQ-004/007 验证层次

本地两发（`cargo test --workspace`、脚本干跑）之外只剩真机三格 `W-20.1..W-20.3`：列表里出现 `IceTranslator`；关掉那一行触发截图必须看到改准的那句且不反复弹任何东西；打开后热键进遮罩、拖框、标注、贴图、托盘、设置这一串照常。这三格只能用户手，`V-003` 记 `BUSINESS_CONFIRMED`，没结论前不冒充 `passed`。

不需要 Mock、不需要沙箱、没有生产观察——本包不引入任何外部服务。

## 影响与回滚

涉及仓库只有 `ice-translator`。运行时行为唯一的变化是那一句提示文案；抓屏、遮罩、标注、贴图、托盘的代码路径一字未动。配置与数据不受影响（`dirs::config_dir()` + `APP_ID`，与 bundle 无关，见 spec 事实 8）。

回滚：单笔 `git revert`。产物在 `dist/`（已忽略），删掉即可，不在仓里留痕。

停止条件（spec REQ-008）：若打包产物出现在列表里、关掉那一行后应用**仍拿得到画面**，说明还有第二条拿画面的路（子进程 `screencapture` 继承宿主授权那条），本包判定失败，退回评审重定范围，不做变通。
