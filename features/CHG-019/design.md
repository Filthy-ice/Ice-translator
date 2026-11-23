Change: CHG-019
Version: v0.1
Spec-Hash: cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

# CHG-019 · Design

## 实现方案

- 仓库：`ice-translator`（分支 main，基线 `27cde90`＝patch181 读数格外宽算式）。
- 涉及文件：
  - **新增** `crates/ice-app/src/system/sck.rs`：ScreenCaptureKit 那一侧的全部脏活——能力判定、
    屏序号→`SCDisplay` 映射、同步桥（带超时）、`CGImage`→RGBA 取像素。遮罩与作业层只看它的返回值。
  - `crates/ice-app/src/system/screen.rs`：**屏规格带上 `CGDirectDisplayID`**（`NSScreen.deviceDescription`
    的 `NSScreenNumber`，苹果的定义就是它）。这一条是实施时补的：`-D<n>` 那个序号只有子进程认得，
    进程内那条只认 ID；**ID 必须与序号来自同一次枚举**，分两头排就会配错屏（D-31~D-34 那一族的前科）。
  - `crates/ice-app/src/state.rs` + `crates/ice-app/src/app.rs`：`ScreenSpec` 多一格 `id`，
    `Job::Freeze` 由 `displays: Vec<u8>` 改成 `screens: Vec<ScreenSpec>`——派发那一刻定死的屏列表
    原样带到抓屏这一步，接缝不再猜"这是哪块屏"。
  - `crates/ice-app/src/jobs.rs`：`grab_one` 从"子进程→解码→删文件"三步，改成**先问能力再分发**
    （新路拿像素、旧路逐字不动）。接缝类型（`FreezeRun`）第三参随之从 `u8` 变成 `ScreenSpec`。
  - `crates/ice-app/src/system/capture.rs`：`Failure` 增一档 `NoPermission`（那句要能行动）；
    `classify_grab`/`grab_args`/`decodable` 这些旧路判据**一字不动**，新路不经过它们。
  - `crates/ice-app/Cargo.toml`：只加 `objc2-screen-capture-kit = "0.3.2"`，
    feature 照 `objc2-app-kit` 那条纪律**显式列模块**，不许开 default。
- 总原则：
  1. **像素只有一条路进 `Freeze`**：新路给 `RgbaImage`、旧路给 PNG 解码后的 `RgbaImage`，
     汇在 `grab_one` 一个出口。两处各造一份 `Freeze` 迟早分岔出"两块屏的缩放读法不一样"。
  2. **屏序号只映射一次**：`display: u8` → `CGDirectDisplayID`/`SCDisplay` 只在 `sck::displays()` 一处排，
     与 `apply_frozen` 配对时用的顺序同源（前科："亮的那块和裁的那块差几像素"）。
  3. **绝不在帧循环里等原生回调**：同步桥只允许出现在 `spawn_blocking`/`thread::scope` 的工作线程上，
     并且**必须带超时**（默认 2 秒）——原生回调丢了不能把截图永远挂住（CHG-010 事实 12 那条规矩的延伸）。
  4. **新路失败就回落旧路，不失败在用户面前**：能力判定为假、建 filter 抛错、取像素为空、超时，
     全部当"这次用旧路"，只有旧路也拿不到才报 `Failure`。权限没给是唯一一档**不回落**的失败
     （回落也一样拿不到像素，报错误导用户）。
- 前置事实（都写进 `spec.md` 事实表，带出处）：现路两屏 `elapsed_ms=320` 且两屏**实际串行**
  （日志逐屏起点差 193ms）；探针同机 10 轮中位：子进程 132.6ms/屏、`SCScreenshotManager` 30.0ms/屏；
  `CGDisplayCreateImage` 已被 SDK obsoleted，不作为选项。

## REQ-001 实现与验证

- 实现：`sck::available()` 先问两件事——系统版本 ≥ 14.0 与 `CGPreflightScreenCaptureAccess()` 为真
  （**预检只问不给，不弹框**）；两者都真才走 `sck::grab(display)`。`grab` 里：
  `SCShareableContent` 取 `displays`（一次，缓存到本轮结束）→ `SCContentFilter(display:excludingWindows: [])`
  → `SCStreamConfiguration { width/height = 该屏 SCDisplay 的光栅尺寸、showsCursor = false }`
  → `SCScreenshotManager.captureImage(contentFilter:configuration:completionHandler:)`
  → 回调里拿 `CGImage`，`sck::to_rgba()` 画进 `CGBitmapContext` 取像素 → `RgbaImage`。
  `jobs::grab_one` 的旧三步只在 `available()` 为假时跑。
- 验证：V-001 无头（分发表：版本×预检四格各走哪条；`to_rgba` 用自绘位图验 alpha 语义与尺寸，
  不依赖真实屏幕）；**屏列表这一格已经钉过**：`state.rs` 那条 `two_screens` 断言现在同时验
  "序号顺序＝派发那一刻的枚举顺序"与"每块屏的 ID 跟着一起过去"（`screens.iter().map(|s| s.id)`）；
  V-006 形状核查（`Freeze` 只在 `grab_one` 一处构造；屏映射只在一处）；
  V-007 真机（截图后遮罩里那块屏就是它自己的画面，双屏各验一次）。

## REQ-002 实现与验证

- 实现：不改日志形状，只让数字变。逐屏那行 `截图：这一块屏抓完 screen=… ms=… got=…` 继续报，
  **另加一条**逐屏的**开始时刻**（`t_start_ms`）——上一版靠"结束时刻−ms"反推才看出串行，
  这次直接记下来，判"有没有真并行"不用再猜。
- 验证：V-008 取证（`tools/check_capture_cost.swift` 重跑一遍存 `evidence/`；应用内连按 10 次，
  `画面已冻结 elapsed_ms` 中位与逐屏 `ms`/`t_start_ms` 一起记）。**达不到推定量级就照实写回规格**，
  不改口径。

## REQ-003 实现与验证

- 实现：`Failure::NoPermission` 新增，文案只说"去哪儿开"（系统设置 → 隐私与安全性 → 屏幕录制）
  与"开完要重启这一份"，不带任何用户文件名；`sck::available()` 里预检为假 ⇒ 直接报这一档，**不回落旧路**
  （旧路也一样拿不到，回落只会把同一件事说两遍）。旧路的 `ToolMissing`/`Corrupt`/`NoPixels` 判定不动。
- 验证：V-001 无头（判定表：预检假 ⇒ `NoPermission` 且旧路不被调用；新路取像素空 ⇒ 回落；超时 ⇒ 回落）；
  V-007 真机（撤销权限后截一次，看那句话能不能行动；重新授权后第一次截图的形状）。

## REQ-004 实现与验证

- 实现：分发只在 `grab_one` 一处，两条分支返回同一个 `Option<Freeze>`；失败分类共用
  `capture::Outcome`/`Failure` 那一套，不新开枚举。非 macOS 侧 `sck` 整个模块 `#[cfg]` 掉，
  `grab_one` 只剩旧路，与今天逐字相同；`Outcome::Unsupported` 那条空实现不动（NFR-7 分档承诺不变）。
- 验证：V-001 无头（分发表覆盖 macOS<14 与非 mac 两格）；V-002 workspace 全量（非 mac 编译面靠既有
  `cfg` 测试与静态核查，本包不新增跨平台分支）。

## REQ-005 实现与验证

- 实现：`SCStreamConfiguration` 的取值集中一支函数 `sck::config_for(display)`，
  阴影/光标/尺寸三件事都在这一处说明白：`showsCursor = false`（对齐 `-x` 的"静默"与现网观感），
  阴影那一档**先用默认**（`excludingWindows: []` 不排除任何窗，`ignoredWindowTypes` 保持默认含 shadow），
  真机比出来不一致再在这一处调，不在调用处调。
- 验证：**只能 V-007 真机**——同一屏同一内容，新旧各抓一张并排比：窗口阴影、屏圆角、光标、色偏、
  1×/2× 缩放。无头不许冒充这一条的结论（本仓老规矩：观感只有用户眼睛能判）。

## REQ-006 实现与验证

- 实现：`objc2-screen-capture-kit` 显式列 feature（只开 `SCShareableContent`/`SCDisplay`/
  `SCContentFilter`/`SCStreamConfiguration`/`SCScreenshotManager` 一族），
  `objc2`/`objc2-foundation`/`block2` 复用现有版本不升不降。
- 验证：V-004 `cargo tree -e normal` 前后对比**只许多这一个名字**；多出来的传递依赖逐条写进 evidence；
  V-003 clippy `-D warnings`；V-005 `./sdd scan`。

## REQ-007 实现与验证

- 实现：只碰 `grab_one` 分发、`sck` 新模块、`Failure` 加一档。热键、选区层、认窗、
  复制/保存/对勾、贴图、翻译链、config 结构一律不动；`capture::capture`（交互式 `-i`）
  先查调用点（Q-005），本包不删。
- 验证：V-002 workspace 全量、V-006 形状 grep（旧路那三步的函数仍在且只被"回落"那一支调用）、
  V-007 真机回归（截图→选区→标注→对勾钉住→翻译，整条链与 181 那版一致）。

## 影响与回滚

- 影响面：截图入口的第一段等待时间（用户能直接感到）；依赖面多一个 crate 名；
  临时目录在新路上不再被写（`purge_temp` 仍留着给旧路与历史）；
  权限模型从"系统二进制的授权"变成"本进程自己的授权"（这一条是行为变化，不是实现细节，见 Q-001）。
- 回滚：按笔 `git revert`——① 分发接线一笔（退回去就是纯旧路）、② `sck` 模块与依赖一笔。
  观感对不上或权限归属不可接受时，先退①，代码留在仓里不接线（本仓既有做法）。
- 不改的东西：选区层几何与手势、遮罩开窗时序、标注对象模型、贴图链、历史与隐私规矩。

## 验证层次

- 本地无头：V-001（`sck` 分发表、`to_rgba` 像素语义、失败分类映射、屏映射单点）、
  V-002（workspace 全量）、V-003（clippy `-D warnings`）、V-004（`cargo tree` 只多一个名字）、
  V-005（`./sdd scan`）、V-006（形状 grep：`Freeze` 单点构造、旧路只被回落调用）、
  V-008（探针重跑 ＋ 应用内 10 次中位与逐屏时间轴）。
- 真机（只能用户本人）：V-007 / W-19.1——① 观感逐点一致（阴影/圆角/光标/色偏/缩放）；
  ② 首次权限弹窗归属与"开完重启"那句话能不能行动；③ 双屏是否真并行（看新加的 `t_start_ms`）；
  ④ 无白闪、自家窗不消失这两条老口径不退。
- 无沙箱/生产操作；不 push（待批队列纪律）。
