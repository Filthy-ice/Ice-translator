Change: CHG-024
Version: v0.1
Spec-Hash: c1bcef0caa9b7c6b95e7efb20448b4f8e910098ac622814c229dbea4b2598a51

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 位置簿记：state.rs 的已关闭队列改成「路径＋落点」并新增改写落点的入口，close_pin 记下关闭那一刻的落点、next_browse 带出落点；pin.rs 在已读外框那一处发现左上角变了就发「贴图移动了」意图（不存坐标、不发移动指令）；app.rs 处理该意图并让「打开上一次」把落点传给建窗 | ice-translator | REQ-501
  Code/Test: crates/ice-app/src/state.rs, crates/ice-app/src/system/pin.rs, crates/ice-app/src/app.rs
- [x] T-002 位置用例：关闭后队首带落点、恢复的落点等于关闭前、落点改写后再关闭用新落点；既有去重与队首顺序用例只因类型变化机械改动 | ice-translator | REQ-501
  Code/Test: crates/ice-app/src/state.rs
- [x] T-003 按键与复制日志：贴图窗按键按下留一行（键名、修饰键、焦点、意图），贴图复制留一行结果（成败、尺寸），info 级，不含图像与文字内容 | ice-translator | REQ-503
  Code/Test: crates/ice-app/src/system/pin.rs, crates/ice-app/src/app.rs
- [x] T-004 文档：docs/06-test-cases.md 加 W-24.1（恢复到关闭前位置）与 W-24.2（点图 ⌘C）；docs/05-dev-guide.md 写明用 open --stdout 把应用日志接到文件 | ice-translator | REQ-503
  Code/Test: docs/05-dev-guide.md, docs/06-test-cases.md
- [ ] T-005 ⌘C 修法与无头用例：按真机日志读数定修法后实施（读数出来前不动代码） | ice-translator | REQ-502
