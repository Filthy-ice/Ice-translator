# STATE（由 change.json 生成）

| Change | Version | Status | Title |
|---|---|---|---|
| [CHG-001](../features/CHG-001/spec.md) | v0.1 | ACCEPTED | 引入 SDD 工作流引擎到 Ice-translator 仓库 |
| [CHG-002](../features/CHG-002/spec.md) | v0.1 | ACCEPTED | 翻译引擎层：机翻通道、AI 通道与不可译内容保护 |
| [CHG-003](../features/CHG-003/spec.md) | v0.1 | ACCEPTED | 全量界面：翻译闭环、设置页与密钥边界、系统集成 |
| [CHG-004](../features/CHG-004/spec.md) | v0.7 | IMPLEMENTING | 简洁悬浮窗：可缩放窗体、拖动与吸附、瞬时形态切换、窗内引擎切换、自动反向 |
| [CHG-005](../features/CHG-005/spec.md) | v0.1 | IMPLEMENTING | 图片翻译 P6：macOS Vision 本地识别、行合并与可编辑识别结果 |
| [CHG-006](../features/CHG-006/spec.md) | v0.1 | IMPLEMENTING | 图片翻译 P7：原文擦除与译文回填、覆盖层降级、导出与三阶段进度 |
| [CHG-008](../features/CHG-008/spec.md) | v0.2 | IMPLEMENTING | 菜单栏托盘与关窗收进托盘：FR-5.4 新增、FR-5.2 前半句按用户改判 |
| [CHG-009](../features/CHG-009/spec.md) | v0.6 | SPEC_REVIEW | 区域截图与钉屏贴图（FR-2.10 扩体）：框选 → 钉住 → 点一下才译 |
| [CHG-010](../features/CHG-010/spec.md) | v0.5 | APPROVED | 自绘截图选区层：先冻结整屏、再拖可调选框、确认后钉住 |
| [CHG-011](../features/CHG-011/spec.md) | v0.1 | APPROVED | 贴图收尾：带子改浮空药丸 + 首用提示（以后不再提示） |
| [CHG-012](../features/CHG-012/spec.md) | v0.1 | DESIGNED | F2 依次累积翻历史（改口 CHG-009 REQ-006） |
| [CHG-013](../features/CHG-013/spec.md) | v0.1 | APPROVED | 截图不再收起自家窗口（改口 CHG-009 REQ-010） |
| [CHG-014](../features/CHG-014/spec.md) | v0.2 | IMPLEMENTING | 截图标注层：框/箭头/直线/铅笔/序号/文字/马赛克 + 像素橡皮擦 + 粗细色板 + 对勾挪最后 |
| [CHG-015](../features/CHG-015/spec.md) | v0.1 | APPROVED | 标注撤销与钉住后再编辑 |
| [CHG-016](../features/CHG-016/spec.md) | v0.3 | IMPLEMENTING | 标注对象模型：可选中二次编辑、全控制点、跨重启持久化（对齐 某截图工具，取代 CHG-014/015 像素层） |
| [CHG-017](../features/CHG-017/spec.md) | v0.4 | SPEC_REVIEW | 截图标注：二级样式药丸（线样式/数字粗细/色块，每工具各存不共用）＋选框宽高像素输入与比例锁定 |
| [CHG-018](../features/CHG-018/spec.md) | v0.1 | IMPLEMENTING | 遮罩文字标注支持多行：回车换行、失焦落字，落墨按行排版 |
| [CHG-019](../features/CHG-019/spec.md) | v0.1 | IMPLEMENTING | 截图冻结帧改进程内 ScreenCaptureKit 一次性抓屏（现路 320ms/两屏 → 探针 30ms/屏），并去掉临时 PNG 落盘 |
| [CHG-020](../features/CHG-020/spec.md) | v0.2 | IMPLEMENTING | macOS 应用外壳：最小 .app 打包 |
| [CHG-021](../features/CHG-021/spec.md) | v0.2 | IMPLEMENTING | 遮罩抬到系统菜单弹层之上、屏顶探出一截，一轮只留一个选框（改口 CHG-010 REQ-101/102） |
| [CHG-022](../features/CHG-022/spec.md) | v0.1 | IMPLEMENTING | 截图遮罩·单击判据合一（修 D-59：在识别窗里框选不再交出整扇窗） |
| [CHG-023](../features/CHG-023/spec.md) | v0.3 | VERIFIED | 敏感信息门禁覆盖全仓文件，拦截词表改摘要存放，补第三方许可清单与全历史词扫描 |
| [CHG-024](../features/CHG-024/spec.md) | v0.5 | IMPLEMENTING | 贴图两件事：「打开上一次」回到关闭前的位置；点图按 ⌘C 直接复制 |
