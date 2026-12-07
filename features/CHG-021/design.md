Change: CHG-021
Version: v0.1
Spec-Hash: f19c98d1b33238d04085f223d7170c58d8f6db20d2af1204dd9e36f2dc7fba8d

# CHG-021 · Design

## 实现方案

仓库 `ice-translator`，分支 `main`（按 `codebase/repositories.json` 登记）；提交基线 `881869d`（patch 232），本包改动 2026-12-07 落在工作树、尚未提交。涉及两个源文件为主（`system/cover.rs`、`system/selection.rs`）＋一处调用点（`app.rs`）＋依赖声明（`Cargo.toml`/`Cargo.lock`）＋三处文档登记。

**核心区分（全包的命门）**：D-54 的前四版把"遮罩盖住系统"实现成"**去改系统**"（下发表现选项收菜单栏／收 Dock／禁苹果菜单）；本包改成"**只改我们自己那扇窗在哪一层**"。层级图（spec 事实 1）是这条改道的依据：我们原来在 25，系统菜单弹层在 101——**压不住比自己高的层，藏什么都是白藏**。屏顶那行是另一件事（事实 3）：它归菜单栏的**事件区**，与层级无关，只能靠把幕布向屏外探出去解决。**两件事分属 REQ-201 与 REQ-202，别混成一处改动。**

模块落点（行号取 2026-12-07 工作树）：

| 落点 | 改什么 | 为什么在这里 |
|---|---|---|
| `crates/ice-app/src/system/cover.rs:219` | `cover_level()` 由 25 改 **102**，档位钉死；临时取证开关 `ICE_COVER_LEVEL` 删除 | 唯一写层级的出处（CHG-010 V-007），改一处全生效；档位换不来顶行（事实 3），留开关是误导 |
| `cover.rs:235` / `:239` / `:66` | 新增 `pub const TOP_OVERHANG: f32 = 10.0` 与 `overhang()`，`cover_display` 请求 `rect_of(overhang(target))` | AppKit 原点左下 ⇒ 只加高度、`origin.y` 不动，就是"只向屏外上探"；请求与读回仍走原来那一对 |
| `cover.rs`（原表现选项那一段） | **整段删除**：`pump_chrome`／`chrome_action`／`ChromeAction`／`ACTIVE`+`FAILED`／`suppressed_options`／`describe_exception` | D-54 前四版的载体；改道后没有任何调用方，留着等于把"动系统 UI"这条路留在仓里 |
| `crates/ice-app/src/app.rs:2443` | 去掉每帧那次 `cover::pump_chrome(...)` 调用 | 删除闭包内 AppKit 调用是 228 那笔的教训；这条路整个不要了 |
| `crates/ice-app/Cargo.toml:61-67` | `objc2` 退回不带 `exception` feature（`Cargo.lock` 随之少 `objc2-exception-helper`） | 那个 feature 只为"接住 `setPresentationOptions` 抛的系统异常"而开（229 加的）；调用删了它就没用 |
| `selection.rs:2104` / `:2136` / `:2143` / `:2149` / `:2169` | `let pad = vec2(0.0, cover::TOP_OVERHANG)`；`field`／`ann_field` 原点改成 `pad.to_pos2()`；光标读数 `here` 减 `pad`；压暗层铺画范围用 `field.bounds`（不再 `ui.max_rect()`） | 窗比屏在顶上多一截 ⇒ 窗口坐标不等于屏幕坐标，**处处减同一个量**；引用 cover 那一个常数，不许两处各写数字 |
| `selection.rs:2092` | 那扇子窗 `with_inner_size(屏高 + TOP_OVERHANG)` | 与 `cover_display` 请求的是同一块大窗；两边不一致时框架每帧按自己的 viewport 值把窗摆回去，抬层永远收敛不了 |
| `selection.rs:1004` | `uv_of(rect, points, at)` 加第三个参数并减 `at`；三处调用（`:2180`／`:2191`／`:2228`）传 `pad` | 除法仍只有一处（`:6056` 形状核查守着）；不减 `at` 就是框里的画面比框高一个探出量 |
| `selection.rs:1144` / `:1156` | 新增 `boxed_screen`／`claim_box`：一格 `Option<u8>`，按轮号 keyed | 归属是**轮内**事实，跨轮不许串（D-42 那套轮号语义复用） |
| `selection.rs:2567` | 抬手且 `!tap && next.rect.is_some()` 才 `claim_box(...)`；认领时把另一块屏那一格 `remove` 并 `wake_mask` 点名重画 | 挂在抬手而不是按下（事实 11）；子窗不会自己醒也不会互相醒（D-36 同族） |
| `docs/05-dev-guide.md:299` | D-54 那一行按 12-07 定案改写（层级图、事件区、探出 10 点、不再动系统） | 坑表是这套机制的下一次读手入口 |
| `docs/06-test-cases.md:354` | W-6.10 改判（不弹菜单＋贴最上沿出框＋画面与框对齐＋Dock 不再收放）；**新增 W-6.11**（跨屏一轮一框三格） | 真机那两格只有用户能测 |
| `docs/07-acceptance.md` | 一行缺陷账：D-54（12-07 定案，含四版走过的错路）与 D-58（新登） | 验收与追踪矩阵对齐 |

**关键约束**：写层级仍只一个出处（`cover.rs`）；uv 除法仍只一处；`selection.rs` 不许出现第二个"10"；D-45 那道 `any_selection` 闸保留不动；不动 CHG-010 任何文件与批准快照；不新增配置字段、不新增 crate 名。

## REQ-201 实现与验证

调用链（改后）：热键／按钮 → `submit_capture` → 抓屏（CHG-019 那条，不动）→ 回信建遮罩 → 每块屏一扇子窗 → `cover::cover_display(title, 屏矩形)`：**先 `setLevel(102)` → `setFrame(屏矩形 + 顶边一截)` → 再 `setLevel(102)`**（抬层与对位反复一次是 CHG-010 实测的收敛写法，原样保留）→ 读回 `frame` 当 `Cover.frame`。截图期**没有任何一处**再碰 `setPresentationOptions`，`app.rs` 里那次每帧调用一并删掉。

```rust
/// 遮罩该待的窗口层级。**`NSWindowLevel` 在 objc2 里就是 `isize` 的别名**，所以这里直接给数。
/// 菜单栏每屏一扇在 24、状态栏小条在 25、系统菜单的弹层在 101 ⇒ 取 102 压过弹层。
#[cfg(target_os = "macos")]
fn cover_level() -> objc2_app_kit::NSWindowLevel { 102 }
```

验证：无头 `the_mask_outranks_the_system_menu_popup_layer`（断言档位＝102，注释里写着本机那组实测台阶）、`the_mask_never_touches_the_system_chrome`（读 `cover.rs`/`app.rs`/`selection.rs` 三处源码文本，grep 不到 `setPresentationOptions`）、静态 `grep -R "setPresentationOptions" crates/` 归零 ＋ `cargo tree` 比对确认少一个 crate 名。真机 W-6.10：两屏左上角各起一笔，**不弹菜单**；遮罩期**Dock 不再消失／恢复**（口径变化，spec 已写明）。合成按键不算取证（事实 7）。

## REQ-202 实现与验证

`cover.rs` 负责"窗比屏大"，`selection.rs` 负责"大出来的那一截在换算里减回去"，两侧共用 `cover::TOP_OVERHANG` 这一个常数：

```rust
pub const TOP_OVERHANG: f32 = 10.0;   // 只向顶边探出，AppKit 原点左下 ⇒ 高度加、origin.y 不动

fn overhang(target: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(target.min, egui::vec2(target.width(), target.height() + TOP_OVERHANG))
}
```

遮罩内部：`pad = vec2(0.0, TOP_OVERHANG)` → `field`／`ann_field` 的原点是 `pad.to_pos2()`（屏那一块在**窗口内**的矩形），`here` 减 `pad`，压暗铺 `field.bounds`，`uv_of(rect, points, pad)` 减 `pad`，子窗 `with_inner_size` 带同一截。**为什么压暗不铺满整扇窗**：探出那一截在屏外，画了也只是让 uv 多算一截空边（而且顶部会多出一条谁也看不见的暗带）。

验证：无头 `the_mask_grows_upward_only`（只许顶边多出 `TOP_OVERHANG`，`min` 与宽度不动——动了就是整张图往上偏）、`the_field_insets_by_the_same_overhang`（文本核查：`selection.rs` 必须出现 `cover::TOP_OVERHANG`）、既有 uv 换算用例（`:6005`~`:6047` 那组）跟着第三参改判；真机 W-6.10 补两句——贴最上沿起笔**能出框**、**框里的画面与框对齐不偏 10 点**。

## REQ-203 实现与验证

归属与清理都 keyed 在轮号上，复用 D-42 那套格子语义（同一 `frozen_id` 才算一轮）：

```rust
fn boxed_screen(root: &egui::Context, frozen_id: u64) -> Option<u8>;      // 这一轮的框归哪块屏
fn claim_box(root: &egui::Context, frozen_id: u64, display: u8) {
    match boxed_screen(root, frozen_id) {
        Some(prev) if prev == display => {}                              // 同屏反复拖，不清
        Some(other) => { /* remove 另一块屏那一格 + insert 新归属 */ wake_mask(root, other); }
        None => { /* 首次认领 */ }
    }
}
```

调用点在抬手分支（`selection.rs:2567`）：`settle_tap` 判完再决定——**判成框选**才认领；单击那一支随后会被丢回"没有"，若按下就清会吃掉用户刚框好的框（事实 11）。清理之后必须 `wake_mask(root, other)` 点名让另一扇遮罩重画：子窗之间不会互相唤醒（D-36 的教训），不点名的话旧框会继续画着。日志一句 `遮罩：{screen} 屏落定新框，{other} 屏那一格作废（一轮只留一个框）` 便于真机对着看（`display` 在 tracing 字段语法里被占用，先在宏外落成整数）。

验证：无头 `a_new_box_on_the_other_screen_voids_the_old_one`——两格真存储 + 轮号 10：自认领不清自己、跨屏认领让另一格 `rect.is_none()`、轮号 11 无归属、`any_selection` 仍为真；**这条测过能红**（把 `remove` 那句拿掉立刻失败，恢复即绿）。真机 **W-6.11** 三格（左→右只剩右、反向、另一屏快速单击不清旧框）。

## REQ-204 实现与验证

登记：`docs/07` 加一行缺陷账（D-54 定案＋D-58 新登），`docs/05:299` 与 `docs/06:354`（W-6.10 改判）＋新增 W-6.11；本包 spec/design 双向指认 CHG-010 的 `spec.md:51`、事实 8/19、design §6/§8/§9 与 `evidence/*-V-005.txt` 中 `level=25` 那几份**已过期**。**不改 CHG-010 任何文件、不回去改它的批准快照**（与 CHG-013 对 CHG-009 的做法同形）。CHG-014/016/018/019 的证据随各自收口重录，本包只登记不动它们。

顺序上本包与那四笔IMPLEMENTING 的冲突（spec 事实 9）：代码已经落在树里，那四笔已录证据的 `tree_hash` 已过期，**这是既成事实不是新决定**；收口时由用户决定先重录哪一笔，本包不自跑 `./sdd record`。

不变边界与静态：`./sdd scan`、`python3 -B tools/check_staged.py`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（当前 923/0/7）、`cargo tree` 比对基线、grep 两条（`setPresentationOptions` 归零、`.setLevel(` ≤1 个文件）；文案与日志不含文件名与其他项目内容。

## 影响与回滚

涉及仓库 `ice-translator`；文件 `system/cover.rs`／`system/selection.rs`／`app.rs`／`Cargo.toml`／`Cargo.lock` ＋ `docs/05`／`docs/06`／`docs/07`。兼容性：无配置与数据迁移（层级与外溢都是运行态，选区归属是临时格）；行为差异两处——**遮罩期 Dock 不再收放**（改由 102 层盖住）、**另一块屏落定新框会清掉本屏旧框**。依赖树净减一个 crate 名。

回滚条件：W-6.10 真机顶行仍拿不到按下（停止条件 4）、W-6.11 第三格红（停止条件 6）、画面与框错位且修不掉（停止条件 5）。回滚方法：revert 本包 commit（层级回到 25、表现选项那一段随之回来，`exception` feature 也要跟着恢复）；CHG-010 的快照未动，历史口径自动可查。

## 验证层次

本地无头（`cargo test --workspace`）锁三格新判据（102 档、只向顶边、跨屏互斥）＋两条形状核查（单一出处、单一除法）＋既有 923 项不回退；静态（`./sdd scan`／`check_staged.py`／`cargo tree`／两条 grep）锁边界与依赖收缩；真机 **W-6.10 改判**＋**W-6.11 三格**（`BUSINESS_CONFIRMED`）——这两格**只有用户本人按键能证**（事实 7），**不许拿日志或合成事件冒充**。证据重录（CHG-010 V-005 那档 `VERIFIED_RUNTIME`）随本包验收后单独授权。
