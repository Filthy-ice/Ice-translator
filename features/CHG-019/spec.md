# CHG-019 · 截图冻结帧改进程内 ScreenCaptureKit 一次性抓屏（现路 320ms/两屏 → 探针 30ms/屏），并去掉临时 PNG 落盘

## 原始意图与来源

用户 2026-11-23 晚一句"没问题了。继续开发吧。"——本包不是新需求，是待办队列里挂了 4 天的一条：
任务 #135「CHG-019 待开包：抓屏换进程内 ScreenCaptureKit」。它服务的是更早的三条既有诉求：

1. **遮罩首帧白屏**（任务 #106 / #107、CHG-010 事实 12）：从热键到"画面已冻结"之间那段空白，
   用户看到的是白屏或自家窗不见了，而不是"屏幕被冻住"。
2. **截图不收起自家窗口**（CHG-013，patch111）。
3. **双屏那一格的等待**（CHG-010 事实：排队抓的时候第二块要等第一块整个子进程跑完）。

**参照**：只参照系统框架自己的公开 API 与本机实测数字，不取任何第三方产品的实现或素材。

## 目标与非目标

**目标**

- macOS 上把"冻结整屏"这一半从**子进程 `/usr/sbin/screencapture` + 临时 PNG 落盘 + 纯 Rust 解码**
  换成**进程内 ScreenCaptureKit 的一次性截图**（`SCScreenshotManager`，macOS 14.0+），
  直接拿到 `CGImage` → RGBA 纹理输入。
- 新路上**不再往 `/tmp` 写屏幕内容**：那条"解码与否都要删"的规矩（`jobs.rs:62`）在新路上变成"根本不写"。
- 失败与权限的判据**保持有序**：拿不到像素、权限没给、屏序号越界，各有一句能行动的话；
  不许把"没权限"说成"用户取消了"（REQ-106 那条判据的延续）。
- 现路**留着当退路**：macOS < 14 与非 macOS 走原来那条子进程路，两条路同一个 `Outcome` 形状，
  不写第二套判定（与 `capture.rs` 现有 `#[cfg]` 一条形状的做法一致）。

**非目标**

- **不改选区层**：CHG-010 已经定了"换掉的是选区那一半，不是抓屏那一半"（`features/CHG-010/design.md:26`）；
  本包就是把那句话里"抓屏那一半"补做掉，选区、认窗、遮罩开窗、药丸、标注一概不动。
- 不改历史落盘、保存、复制、贴图、翻译链的语义与格式。
- 不引入 SCStream/连续帧采集（只做一次性截图）。
- 不改 config 结构、不改热键。
- 不在本包解决"整窗截图（认窗那一格）"是否也换——见 Q-003。

**仓库范围**（由源码证据定位）：`crates/ice-app/src/system/capture.rs`（抓屏与有序判定）、
`crates/ice-app/src/jobs.rs`（`grab_one` 的"抓→解→删"与并行调度）、
`crates/ice-app/Cargo.toml`（依赖与 feature 白名单）、
`tools/check_capture_cost.swift`（本包取证脚本，已入库）。

## 事实与假设

| 标签 | 结论 | 来源 / commit / 环境 / 时间 |
|---|---|---|
| FACT | 现路形状：`grab_one` = `capture::grab_screen`（子进程 `screencapture -x -o -t png -D<n> <file>`）→ `image::ImageReader::open(...).decode().to_rgba8()` → **立刻删临时文件** | jobs.rs:51-73、capture.rs:131-140/217-228（2026-11-23 核对） |
| FACT | 每块屏各起一条线程同时抓，`std::thread::scope` 保证返回前全部 join | jobs.rs:376-398 |
| FACT | **两屏实测没有真的重叠**：同一次请求里 screen=1 `ms=192` 结束于 `t_ms=…722099`，screen=2 `ms=127` 结束于 `…722227` ⇒ 两段的**起点相差 193ms**（722100−721907），第二块正好等第一块跑完才开始；整段 `elapsed_ms=320` ≈ 192+127 | 本机应用日志 `/tmp/ice-relaunch-181.log:15-17`，2026-11-23 18:45 会话，request_id=1，screens=2 |
| FACT | 子进程本身的中位耗时 **132.6 ms/屏**（同一台机器、同一轮里 10 次中位） | `tools/check_capture_cost.swift` 输出 A，macOS 26.6.2（Build 25G83）、主屏 1920×1080，2026-11-23 |
| FACT | 进程内 `SCScreenshotManager.captureImage` 中位 **30.0 ms/屏**（同一脚本同一轮，C 段；光栅宽 1920px） | 同上 |
| FACT | `CGDisplayCreateImage` 这条路**已经死了**：SDK 标 `SCREEN_CAPTURE_OBSOLETE(10.6, 14.4, 15.0)`，Swift 侧编译期直接报 "unavailable in macOS"；运行期符号仍在（`dlsym` 查得到），但被 SDK 判死的 API 不许进产品路径 | `MacOSX.sdk/.../CGDirectDisplay.h:383`；探针 B 段输出，2026-11-23 |
| FACT | 探针 A 段里"读盘+PNG 解码 0.6ms"**不能当解码成本用**：`CGImageSourceCreateImageAtIndex` 是懒解码，真正取像素在绘制那一刻。应用侧的解码是 `image` crate（纯 Rust），两者不同一条路 | 探针源码与输出对照，2026-11-23；`jobs.rs:56-59` |
| FACT | 本机 `CGPreflightScreenCaptureAccess()` = **true**（终端发起的进程）；这只证明"这台机器已经给过屏幕录制权限"，**不证明**权限归属换人之后不弹框 | 探针输出，2026-11-23 |
| FACT | ScreenCaptureKit 的 Rust 绑定 `objc2-screen-capture-kit 0.3.2` 存在，与仓库现用 objc2 栈同版本族（`objc2-app-kit 0.3` / `objc2-foundation 0.3`） | `cargo search`，2026-11-23；`crates/ice-app/Cargo.toml:100/128` |
| FACT | `core-graphics 0.23.2` 已在依赖树里（winit 带的），但它暴露的正是上面那条已 obsoleted 的 API | `cargo tree -i core-graphics`，2026-11-23 |
| FACT | 仓库**没有声明过最低 macOS 版本**：`Cargo.toml` 与 `docs/01-requirements.md` 都搜不到 `LSMinimumSystemVersion` / deployment target | grep 于 2026-11-23（所以版本下限要由本包定，见 Q-002） |
| FACT | `objc2-app-kit` 的 `default-features = false` 是**刻意的**：开 default 会多拖进六个 Apple 绑定 crate；依赖面有门禁（`cargo tree` 复扫） | Cargo.toml:42-43/95-98 注释；CHG-017 V-004 那条纪律 |
| HYPOTHESIS | 换进程内之后总耗时从 320ms 掉到 **≤80ms**（两屏串行 2×30ms ＋ 取像素与拷贝），首帧白屏那一段随之缩短 | 由上面两条实测中位推；**批准前不写进验收，实现时以同一脚本与日志重测** |
| HYPOTHESIS | 两屏在 SCK 下可以真正并行（子进程那条被系统串起来了） | 未测；探针只量了单屏串行 10 轮。留作实现期第一条测量 |
| ASSUMPTION | 观感上 `showsCursor=false` ＋ 排除阴影能与现路 `-x -o` 对齐 | **必须真机比**（Q-004）：阴影/圆角/色彩 profile 任何一处不一致都按停止条件退回 |

## 行为与验收

### REQ-001: macOS 14+ 的冻结帧由进程内 ScreenCaptureKit 给

WHEN 用户按热键进入截图（`Job::Freeze` 派发）且本机是 macOS 14.0 及以上
THEN 系统 SHALL 在**进程内**用 ScreenCaptureKit 的一次性截图 API 取每块在线屏的画面，
产物直接是 `Freeze.image`（RGBA）要的那份像素；
AND 该次抓屏 SHALL NOT 起 `/usr/sbin/screencapture` 子进程，SHALL NOT 在 `/tmp` 或任何目录写临时图片文件；
AND 抓屏 SHALL 仍在 `spawn_blocking` / 工作线程里跑，SHALL NOT 出现在帧循环里（CHG-010 事实 12 那条规矩不动）；
AND 每块屏的像素 SHALL 配回**那块屏自己的矩形与缩放**（`apply_frozen` 的配对语义不动，屏序号越界不许当成"抓到了"）。

### REQ-002: 耗时必须真的降下来，而且要能被复查

WHEN 本包合入后在同一台机器、同一套屏上连按 10 次截图
THEN 日志里 `画面已冻结 … elapsed_ms` 的中位数 SHALL 明显低于现路基线（现路基线＝本机 320ms，两屏）；
AND 每次的**逐屏耗时**继续落 `截图：这一块屏抓完 screen=… ms=…`（N0 时间轴那条不动），
并且两屏的**起点差** SHALL 被记下来——上一版正是靠这条时间轴才看出"并行没生效"；
AND 取证 SHALL 用 `tools/check_capture_cost.swift` 与应用日志两样，两者都要写进 `evidence/`；
AND 若实测达不到推定的量级，SHALL 把真实数字写回规格并说明，不许改口径凑数。

### REQ-003: 失败与权限各有一句能行动的话

WHEN 进程内抓屏拿不到像素
THEN 系统 SHALL 落到 `Outcome::Failed` 那一族既有有序判定里，SHALL NOT 出现"取消"这个出口
（静默抓屏里没有用户放弃这一说，`classify_grab` 那段判据的形状保持）；
AND WHEN 屏幕录制权限没给（首次或被撤销）
THEN 系统 SHALL 给出**指明去哪儿开**的那句话，SHALL NOT 说成"截图失败，请重试"这种无法行动的文案；
AND 权限请求 SHALL NOT 在每次截图时重复打扰用户（预检一次、缺了才提）；
AND 首次弹窗的**归属**（弹给谁、几次、拒绝后是什么形状）SHALL 在真机量一次并写回本包事实表。

### REQ-004: 现路留着当退路，两条路同一个形状

WHEN 本机是 macOS 14 以下，或 ScreenCaptureKit 那条路在建 filter / 取像素时不可用
THEN 系统 SHALL 回落到现有子进程路径，行为与本包之前逐字相同（含临时文件"解码与否都要删"）；
AND 非 macOS 平台 SHALL 保持 `Outcome::Unsupported` 那条同签名空实现，本包 SHALL NOT 改动跨平台分档承诺（NFR-7）；
AND 两条路 SHALL 共用同一个 `Outcome`/`Failure` 判定入口，SHALL NOT 出现第二套失败分类或第二句同样的话。

### REQ-005: 观感不许退（这条只能真机判）

WHEN 用同一块屏幕、同一种内容分别用新旧两条路各抓一张
THEN 冻结画面 SHALL 与现路在**这些点上无可见差异**：窗口阴影、屏圆角、光标是否入镜、
色偏与缩放比例（1× 与 2× 屏各比一次）；
AND 进入遮罩时 SHALL 仍然"无白闪、自家窗不消失"（CHG-010 / CHG-013 已定死的口径）；
AND 任何一处对不上，SHALL 按停止条件 1 单笔退回，不许"看起来差不多"过关。

### REQ-006: 依赖面只多一个名字，且要复扫留档

WHEN 本包合入
THEN `cargo tree` 前后对比 SHALL 只多出 ScreenCaptureKit 绑定这一个 crate 名（及其已有 objc2 栈的传递依赖），
SHALL NOT 把 `objc2-app-kit` 的 default features 打开、SHALL NOT 拖进 cloud-kit / core-video / metal 那一族；
AND 对比结果 SHALL 写进 `evidence/`（与 CHG-017 V-004 同一条纪律）；
AND 打包 SHALL NOT 因此新增运行时权限声明以外的改动，若需要 `NSScreenCaptureUsageDescription`
这类 Info.plist 键，SHALL 写清楚加在哪、为什么（见 Q-006）。

### REQ-007: 既有语义逐条回归

WHEN 本包合入
THEN 截图链、热键、认窗、复制/保存/对勾、贴图、翻译链 SHALL NOT 变；
AND `capture::capture`（交互式 `-i` 框选那一支）SHALL 保持原样或明确退役（本包只换"冻结整屏"这一半，见 Q-005）；
AND 无头侧 SHALL 保持 workspace 全绿、`clippy -D warnings` 净、`./sdd scan` 过；
AND 历史与保存路径的隐私规矩不动：**任何界面话与失败文案都不许带上用户文件名**。

## 未决问题

| id | 问题 | 阻塞 | 默认 |
|---|---|---|---|
| Q-001 | 权限归属：换进程内之后首次弹窗弹给谁、几次、拒绝后的形状 | **是**（决定这条路能不能默认开） | 实现期真机量一次，量完写回事实表；若每次截图都弹，判为不可接受并退回子进程路 |
| Q-002 | 最低 macOS 版本：SCK 要 14.0，而仓库从没声明过下限。定成"14+ 走新路、以下走旧路"还是把下限写进产品承诺 | 否 | 按运行时能力判断（`if @available`/版本检查），**不写死下限**；下限要不要对外承诺由用户定 |
| Q-003 | 整窗截图（认窗那一格点出来的整窗）要不要一起换 | 否 | 本包只做"冻结整屏"，整窗那一格等这条链跑稳了再说 |
| Q-004 | 阴影/圆角/光标/色彩 profile 与 `-x -o` 是否逐点一致 | 否 | 实现期同屏对比取证；不一致就调 `SCStreamConfiguration`（`ignoredWindowTypes` 等），调不平就退回 |
| Q-005 | 交互式 `capture -i` 那一支（`capture::capture`）现在还有没有调用方；没有就退役 | 否 | 先查调用点再定，本包不擅自删 |
| Q-006 | Info.plist 是否需要新增权限用途描述键（打包 .app 时才生效） | 否 | 实现期查 ScreenCaptureKit 的权限要求原文，需要就加并写进文档 |
| Q-007 | 两屏在 SCK 下能否真并行（现路实测被系统串了） | 否 | 实现期第一条测量；能并行就并行，不能就串行认账 |

阻塞问题：**Q-001**（批准前先把这一格量出来，或明确接受"量出来再定默认开关"这个顺序）。

## 允许动作与停止条件

- 批准后可动：本地设计、实现、无头测试、clippy/fmt、release 构建与本机重启自测、跑 `tools/check_capture_cost.swift` 取证。
  **不自批、不 push**（推送逐次另要授权）。
- 停止条件 1：新旧两条路抓出来的画面有**任何可见差异**（阴影、圆角、光标、色偏、缩放）——先单笔退回，再继续。
- 停止条件 2：首次权限弹窗归属变成"每次截图都打扰"——判为不可接受，退回子进程路，把这一格写进事实表。
- 停止条件 3：为了接 ScreenCaptureKit 而必须打开 `objc2-app-kit` 的 default features、
  或多出 cloud-kit/core-video/metal 那一族 crate 名——先停下记偏差，不悄悄扩依赖面。
- 停止条件 4：实测耗时没有明显低于 320ms 基线——那是本包存在的唯一理由，判为事实推翻前提，退回评审。
- 公开仓纪律：文案/注释/提交信息不提第三方产品名，统一"某截图工具/同类工具"；改完必 `git grep` 复扫。

## 时间估算

- 开发：1–1.5 人日。大头是异步桥（SCK 的 completion handler → 现有同步 `grab_one` 形状）、
  `CGImage` → RGBA 的那一次取像素（含 1×/2× 与 premultiplied 语义），以及两条路共用判定而不写第二套。
- 验证：0.5 人日（同机 10 次中位、逐屏时间轴、依赖复扫、真机观感对比、权限归属取证）。
- 外部等待：真机走查 W-19.1（观感与权限那一格只能用户本人）约 0.5 个工作日一轮。
