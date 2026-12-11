Change: CHG-024
Version: v0.6
Spec-Hash: f6b33b2cf3151d37c7ce9233b079e08787ab5d58e0932c34c260071f06f1e87c

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 位置簿记：state.rs 的已关闭队列改成「路径＋落点」，close_pin 多收一个"关闭那一刻的位置"参数（取不到回落出生落点）、next_browse 带出落点；app.rs 在关闭出口从 egui 视口登记表读该窗此刻外框左上角，并让「打开上一次」把落点传给建窗；其余任何时候不回写、不发位置指令（pin.rs 不存坐标） | ice-translator | REQ-501
  Code/Test: crates/ice-app/src/state.rs, crates/ice-app/src/system/pin.rs, crates/ice-app/src/app.rs
- [x] T-002 位置用例：关闭时带位置则队首记录等于它、next_browse 带出同一位置、取不到时回落出生落点、都没有时为空；既有去重与队首顺序用例只因多一个参数机械改动 | ice-translator | REQ-501
  Code/Test: crates/ice-app/src/state.rs
- [x] T-003 按键与复制日志：贴图窗按键按下留一行（键名、修饰键、焦点、意图），贴图复制留一行结果（成败、尺寸），info 级，不含图像与文字内容 | ice-translator | REQ-503
  Code/Test: crates/ice-app/src/system/pin.rs, crates/ice-app/src/app.rs
- [x] T-004 文档：docs/06-test-cases.md 加 W-24.1（恢复到关闭前位置）与 W-24.2（点图 ⌘C）；docs/05-dev-guide.md 写明用 open --stdout 把应用日志接到文件 | ice-translator | REQ-503
  Code/Test: docs/05-dev-guide.md, docs/06-test-cases.md
- [x] T-005 ⌘C 修法：贴图窗的事件分派认界面层的"复制"事件（带焦点即派复制意图，与点「复制」同一个意图），保留对带 Command 的 C 键的判读；截图遮罩同一处缺口一并补上，文字输入框带焦点时不抢；配无头用例 | ice-translator | REQ-502
  Code/Test: crates/ice-app/src/system/pin.rs, crates/ice-app/src/system/selection.rs
- [x] T-006 托盘态唤醒：逻辑层发现新贴图入列时发"隐藏态下请求绘制"并叫醒根视口，贴图建窗与识别结果落账不再等下一次输入；配无头用例 | ice-translator | REQ-504
  Code/Test: crates/ice-app/src/app.rs
- [x] T-007 文档：docs/06-test-cases.md 加 W-24.3（托盘态下恢复即现） | ice-translator | REQ-504
  Code/Test: docs/06-test-cases.md
- [x] T-008 贴图自带一条当前提示：state.rs 给贴图加语气/文案/出生时刻与"还活着时的不透明度"，新提示顶掉旧的，寿命与主窗提示条同一常数；app.rs 把贴图复制与遮罩确认并复制的成败两支改写到对应贴图，不再塞主窗提示条 | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/state.rs, crates/ice-app/src/app.rs
- [x] T-009 贴图窗绘制：从主窗提示条抽出共用的"画一条提示"函数，贴图窗在图片中心画前景浮层（不拦鼠标、宽度不超图片、活着时自己续帧） | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/system/pin.rs, crates/ice-app/src/views/mod.rs
- [x] T-010 用例与文档：复制提示落在贴图而非主窗的无头用例；docs/06-test-cases.md 加 W-24.4；docs/03-ui-design.md 的提示条规则补"贴图复制的结果提示画在贴图上"这一例外 | ice-translator | REQ-505
  Code/Test: docs/03-ui-design.md, docs/06-test-cases.md, crates/ice-app/src/state.rs, crates/ice-app/src/app.rs
- [x] T-011 贴图提示时长与样式自成一套（v0.4）：state.rs 加 PIN_TOAST_LIFETIME=2s 与贴图专属的先保持后淡出不透明度/存活入口（Toast 与主窗用例不动）；views 另出一把画贴图提示——近黑圆角药丸底＋白字加粗＋语气色左缘小条；system/pin.rs 换调这把 | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/state.rs, crates/ice-app/src/views/mod.rs, crates/ice-app/src/system/pin.rs
- [x] T-012 用例与文档（v0.4）：贴图提示 2 秒判活、前 60% 恒不透明后段线性、主窗提示条仍 1 秒线性的无头用例；docs/06-test-cases.md 的 W-24.4 期望改口径；docs/03-ui-design.md 贴图提示例外补时长与样式 | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/state.rs, docs/06-test-cases.md, docs/03-ui-design.md
- [x] T-013 时长改判 v0.5：PIN_TOAST_LIFETIME 2s→2.5s（保持段 1.2s→1.5s、淡出段 0.8s→1.0s，占比 60/40 不变），注释与两份文档口径同步 | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/state.rs, docs/03-ui-design.md, docs/06-test-cases.md
- [x] T-014 时长改判 v0.6：保持段 1.5s→2.5s；参数从占比改成绝对分段（PIN_TOAST_HOLD=2.5s、PIN_TOAST_FADE=1s，总寿命=和），主窗线性一族不动；注释与两份文档口径同步 | ice-translator | REQ-505
  Code/Test: crates/ice-app/src/state.rs, crates/ice-app/src/system/pin.rs, docs/03-ui-design.md, docs/06-test-cases.md
