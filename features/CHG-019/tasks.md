Change: CHG-019
Version: v0.1
Spec-Hash: cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 取证入仓与基线固定：tools/check_capture_cost.swift 已入库（A 子进程 132.6ms/屏、C SCScreenshotManager 30.0ms/屏、B CGDisplayCreateImage 被 SDK obsoleted 只查符号不调用）；再补应用内基线一笔——连按 10 次截图，把 画面已冻结 elapsed_ms 中位与逐屏 ms/结束时刻 存进 features/CHG-019/evidence/，并把'两屏实际串行（起点差 193ms）'这条写死成后续对比的基准 | ice-translator | REQ-002
  Code/Test: tools/check_capture_cost.swift, features/CHG-019/evidence.md
- [x] T-002 依赖接入与 sck 骨架：crates/ice-app/Cargo.toml 只加 objc2-screen-capture-kit = 0.3.2 且显式列 feature（SCShareableContent/SCDisplay/SCContentFilter/SCStreamConfiguration/SCScreenshotManager），不开 default、不动 objc2 栈版本；新增 crates/ice-app/src/system/sck.rs：available()（版本>=14 且 CGPreflightScreenCaptureAccess 预检，只问不给不弹框）、displays()（屏序号 u8 → SCDisplay 的唯一映射处，顺序与 apply_frozen 配对同源）、config_for(display)（光栅尺寸/showsCursor=false/阴影保持默认，三件事集中一处） | ice-translator | REQ-001, REQ-005, REQ-006
  Code/Test: crates/ice-app/src/system/sck.rs, crates/ice-app/Cargo.toml
- [x] T-003 同步桥与超时：capture(display) 用 SCContentFilter + SCScreenshotManager.captureImage 的 completionHandler 桥成同步返回，只允许在 spawn_blocking/thread::scope 的工作线程上等（帧循环里等 = 一卡，CHG-010 事实 12），并带 2 秒超时——原生回调丢了不许把截图永远挂住；返回 Option<CGImage>，错误与超时都回 None 由上层判 | ice-translator | REQ-001, REQ-003
  Code/Test: crates/ice-app/src/system/sck.rs
- [x] T-004 CGImage → RGBA 取像素：to_rgba(image) 经 CGBitmapContext 画进 BGRA8 预乘缓冲再落成 image::RgbaImage，尺寸取 CGImage 的像素宽高（不自己乘缩放）；alpha 预乘语义、1x/2x 两档、以及'取到的宽高等于该屏光栅尺寸'三条各钉一条无头断言（自绘位图，不依赖真实屏幕） | ice-translator | REQ-001, REQ-005
  Code/Test: crates/ice-app/src/system/sck.rs
- [x] T-005 grab_one 分发接线：jobs.rs 的 grab_one 先问 sck::available()，真则走 新路 grab→to_rgba→Freeze（不写任何临时文件），假或取像素失败/超时则回落到现有子进程三步且逐字不动；失败分类共用 capture::Outcome/Failure 不新开枚举，新增 Failure::NoPermission（预检为假时直接报这一档且不回落，文案只说去哪儿开与要重启，不带用户文件名）；非 macOS 与 macOS<14 两格保持今天的行为 | ice-translator | REQ-001, REQ-003, REQ-004, REQ-007
  Code/Test: crates/ice-app/src/jobs.rs, crates/ice-app/src/system/capture.rs, crates/ice-app/src/app.rs, crates/ice-app/src/state.rs, crates/ice-app/src/system/screen.rs
- [x] T-006 逐屏时间轴补一格 + 耗时取证：截图：这一块屏抓完 那行除 ms/got/t_ms 外补记开始时刻 t_start_ms（上一版靠 结束时刻-ms 反推才看出串行，这次直接记）；新路合入后重跑探针与应用内 10 次，把中位、逐屏 ms、两屏起点差一起写进 evidence/，达不到推定量级就照实写回规格不改口径 | ice-translator | REQ-002, REQ-007
  Code/Test: crates/ice-app/src/jobs.rs, features/CHG-019/evidence.md
- [x] T-007 回归、依赖复扫与文档收口：cargo tree -e normal 前后对比只许多 objc2-screen-capture-kit 这一个名字，多出的传递依赖逐条写进 evidence/；workspace 全量 + clippy -D warnings + fmt + ./sdd scan + 形状 grep（Freeze 只在 grab_one 一处构造、屏映射只在一处、旧三步只被回落支调用）；docs/06 加 W-19.1 真机走查项（观感逐点、权限归属、双屏是否真并行、无白闪/自家窗不消失），docs/07 登记本包改判；V-001..V-008 在最终基线一次性 check+record | ice-translator | REQ-004, REQ-006, REQ-007
  Code/Test: docs/06-test-cases.md, docs/07-acceptance.md, features/CHG-019/evidence.md
