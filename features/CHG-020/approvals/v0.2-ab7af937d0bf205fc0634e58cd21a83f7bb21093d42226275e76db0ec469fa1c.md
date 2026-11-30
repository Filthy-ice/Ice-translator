# CHG-020 · macOS 应用外壳：最小 .app 打包

## 原始意图与来源

2026-11-25 晚，用户在系统设置 → 隐私与安全性 → 录屏与系统录音 里找不到本应用（原话"怪事，怎么里面没有我们的软件？"）。这件事直接卡住 CHG-019 的真机走查格 W-19.2（"把屏幕录制权限关掉截一次"）——列表里没有那一行，就没得关。

我给了三条路（改文案挪到 P8 / 现在打包一个最小 .app / 先只结 CHG-017），用户选第二条，原话"B吧，本来就是产品。"随后定下两项只有他能定的口径：bundle identifier 用 `com.Filthy-ice.IceTranslator`，版本号出处用 `Cargo.toml` 的 workspace `version`（现为 `0.1.0`）。

本包存在的理由不是"让截图变快"，是**让应用有一个系统认得的身份**：有了它，屏幕录制权限才有"这一行"可勾、可关、可在文档里写清楚去哪儿勾；没有它，用户照着提示找不到东西，我们也永远测不了拒绝路径。

## 目标与非目标

**目标**

1. 一条可重复的打包命令，从已构建的二进制产出一个 macOS `.app`，带固定 bundle identifier 与版本。
2. 产物在「录屏与系统录音」里有自己的一行，能被用户打开、关闭。
3. 权限关闭时，应用给的是一句**照着做走得通**的话（今晚实测：现在那句"勾上本应用"在裸跑形态下无处可勾）。
4. 打包形态下既有功能链路不变（热键、遮罩截图、标注、贴图、托盘、设置读写、钥匙串）。
5. **重打包不再作废用户已勾的那条授权**：签名身份锚在本机自签证书上而不是 cdhash 上。这一条是 v0.2 加进来的，起因是事实 6——两天里我重打包两次，把他整轮走查打回起点（他原话"我之前这个就是开启的，结果新启动的这个还让我开启，负负为正是吧？"）。出路是他 2026-11-27 定的，原话"A方案，直接治本"。

**非目标**（本包一律不做，要做另开包）

- 开发者证书签名（要向发证机构申请的那种）、Notarization、Gatekeeper 放行策略。**v0.2 改了一格**：本机的**自签**代码签名身份现在做了（REQ-009/REQ-010），因为它不是发布签名，只是为了让系统按证书而不是按 cdhash 认我们；`spctl` 对自签产物仍判 rejected，这条留给发布物（P8）。
- `.dmg` / 安装包 / 自动更新 / 安装到 `/Applications` 的引导。
- Windows 侧对应物（exe 打包、图标、目录）。
- 图标。含两半：外观本身（Dock 磁贴留白那格挂在既有任务 #51）与 `.icns` 打包（Q-002 已判后置）。**后果要说白**：本包产物在「录屏与系统录音」里只有系统那张通用壳图标，用户只能靠名字认——今晚用户亲眼问过"人家的都是自家图标，我们的怎么像小三生的"，答案是"壳里连 `Contents/Resources` 都没有"。这条已定但**不在本包做**，等 #51 的留白口径定稿后与 `.icns` 一起出，免得图标动一次就要重生成一套、还连带把授权记录作废一次。
- 任何自动改动用户隐私设置的行为：`tccutil` 只写进文档当救济，不由应用或脚本自动执行。

## 事实与假设

| 标签 | 结论 | 来源 / commit / 环境 / 时间 |
|---|---|---|
| 事实 1 | 现在跑的是裸 Mach-O，没有应用身份：`flags=0x20002(adhoc,linker-signed)`、`Info.plist=not bound`、`Identifier=ice_translator-636c85640e635808`、`TeamIdentifier=not set`；仓内 6 层深无 `.app`，`tools/` 无打包脚本 | `codesign -dv target/debug/ice-translator`、`find`、`ls tools/`（本机，2026-11-25 17:5x） |
| 事实 2 | **裸跑时屏幕录制权限记在宿主身上**：同一个探针二进制，从终端直接跑 `preflight=true`、`windows=57/238` 有窗口名、SCK 给到 2 块屏——而它的 bundle id 用户从没勾过 | 探针 v1 直跑（2026-11-25 18:0x，macOS 26.6.2） |
| 事实 3 | **装进 `.app` 用 `open` 起就换成自己的身份**：`preflight=false`、`windows=4/227`（只剩自己的名）、SCK `SCStreamErrorDomain/-3801`；tccd 记 `responsiblePath: /Applications/IceTranslatorProbe.app`，`target PID == responsiblePID` | 探针 v1/v2 经 `open -W` 起（2026-11-25 18:06–18:07） |
| 事实 4 | **`.app` 放在 `/tmp` 里，那一行渲染不出来**：TCC 库里有记录（设置面板会来问），但 `handle_TCCAccessCopyInformation(): failed to find an Application URL for bundle ID` ⇒ 面板列不出。挪进 `/Applications` 后这句错误不再出现 | `/usr/bin/log show --predicate 'eventMessage CONTAINS "IceTranslatorProbe"'`（18:06 vs 18:07 对比） |
| 事实 5 | **屏幕录制这一项系统不弹框**：`Service kTCCServiceScreenCapture does not allow prompting; returning denied.`；实测 `CGRequestScreenCaptureAccess()` 返回 `false` 且屏幕上没有任何框 | tccd 日志 18:07:46 + 探针 v2（同一发） |
| 事实 6 | **adhoc 重签会让已勾的授权失效**：用户把开关打开后（设置读到 `kTCCServiceScreenCapture com.Filthy-ice.IceTranslatorProbe full`），下一次运行仍被拒，原因是 `Failed to match existing code requirement for subject … `——记录锁的是当初那个 cdhash，重编一次哈希就变 | 设置侧日志 18:16:11（`full`）↔ tccd 18:16:43（mismatch） |
| 事实 7 | 救济有效且只影响那一条记录：`tccutil reset ScreenCapture com.Filthy-ice.IceTranslatorProbe` 返回 `Successfully reset …`，之后再请求不再出现 mismatch 那句，回到"从没给过"的干净状态 | 本机执行（18:17:0x） |
| 事实 8 | 应用运行不依赖 bundle，也不依赖当前目录：图标是 `include_bytes!("../../../assets/icon/icon-1024.png")` 编进二进制后经 `setApplicationIconImage` 上的；配置与数据走 `dirs::config_dir()` / `dirs::data_dir()` + `APP_ID="IceTranslator"`；抓屏临时文件走 `std::env::temp_dir()`；单实例锁是 PID 文件 | `main.rs:138`、`dock.rs:58`、`config.rs:574,590`、`capture.rs:308`、`single_instance.rs:84` |
| 事实 9 | 仓库早就把打包记在案：`docs/05-dev-guide.md:61-62` 规定 `sdd`/`tools/`/`features/`/`quick/`/`incidents/`/`project/`/`codebase/`/`templates/`/`skills/`/`tests/` 属开发工作区、不进 `.app` 产物（"P8 的打包脚本按此排除"）；`:255` 写了"需打包 `.app` 才有 Dock 图标与正常生命周期" | `docs/05-dev-guide.md`（2026-11-25 读） |
| 事实 10 | **adhoc 给不出可锚的身份**（v0.2 起因）：想给 adhoc 指定一条稳定的 designated requirement，`codesign --force --sign - -r='identifier "…"'` 直接报 `Requirement syntax error(s): line 1:1: unexpected token: identifier`——指定要求必须锚到一张证书上，adhoc 没有可锚的证书；`codesign -d -r-` 读回的是 `designated => cdhash H"…"`，每重编必变。所以事实 6 不是配置问题，是 adhoc 的天花板 | 本机 2026-11-26 晚实测 |
| 事实 11 | **换自签证书后那条要求锚在证书上、不随内容变**：同一张证书签两个**内容不同**的二进制（`/bin/ls`、`/bin/pwd` 的副本，identifier 都写 `com.Filthy-ice.DrProbe`），`codesign -d -r-` 读回两条一模一样：`designated => identifier "com.Filthy-ice.DrProbe" and certificate leaf = H"368f4482…d2d2"`；打包产物同样锚证书。这就是"重打包不再作废授权"的根据 | 本机 2026-11-27 实测（macOS 26.6.2） |
| 事实 12 | **建身份全程没弹框**：`security import <p12> -T /usr/bin/codesign` + `security add-trusted-cert -p codeSign` 之后 `security find-identity -v -p codesigning` 立刻列出 1 valid identity，`codesign --verify` 报 `valid on disk / satisfies its Designated Requirement`，第一次签名也没弹钥匙串授权框。两个坑一并记下：① `-r-` 把要求打在 **stdout**、`Executable=` 打在 stderr，只扫 stderr 就读不到（我第一版就扑空在这）；② `security import` 单独导 PEM 私钥会造出一个没 label、命令行删不掉的孤儿密钥（`security` 只有 `delete-identity`/`delete-certificate`），所以证书和私钥必须走 pkcs12 一起进 | 本机 2026-11-27 实测 |
| 事实 13 | **授权跟着证书走，端到端实测闭合**（这一条才是 A 方案的验收，比事实 11 的 DR 对照更接近故障现场）：清完旧记录重勾之后，证书壳启动日志 `进程内抓屏已预热 screens=2`；**同一份代码 adhoc 签的那次是 `screens=0`**，而面板里那一行明明显示 ON。随后拿**内容完全不同**的二进制（11-25 那份 debug 产物 35MB，对照现在这份 18MB）重新打包一次、**不清 `tccutil` 也不重勾**，起来仍是 `screens=2` | 本机 2026-11-27 真机实测，用户在场；读数在 `/tmp/ice-cert-196b.log`（0）与 `/tmp/ice-w205.log`（2） |
| 事实 14 | **签名不匹配时，弹设置面板的是系统不是我们**：adhoc→证书那一次，`open` 起应用是 16:17:23、System Settings 起来是 16:17:27（差 4 秒），而仓里没有任何打开面板的代码——搜 `CGRequestScreenCaptureAccess`/`NSWorkspace`/`systempreferences` 只剩 `sck.rs:112` 一句注释。用户据此看到的两个信号互相矛盾：**面板里那一行是 ON，系统却按没授权算**，这正是"你怎么还在打开这个设置，现在是开启的啊"的成因。与本包 Q-003"不加跳转动作"不冲突 | 本机 2026-11-27 实测（`ps` 的启动时刻 + 全仓搜索） |
| 假设 H1 | 探针证明的是"最小壳（无 `.icns`、无 entitlements、adhoc）足以拿到自己的那一行"。真产品 `IceTranslator.app` 用同一形状也能拿到，且关掉那一行后能看见本包的提示语 | 探针四发（事实 2/3/4/5）；**待真产品验证**，未验前不作为承诺 |
| 假设 H2 | 放 `.icns` 不影响那一行出现，只影响 Finder 与"＋"表里好不好认（探针全程没图标也进了状态读取）。**已定后置**，本包不碰；用户 2026-11-25 看到面板里我们是通用壳图标后说"那这个东西往后面放。不急。" | 事实 4/6 全程无 icns；面板截图 2026-11-25 18:2x |
| 假设 H3 | release 二进制装进壳后既有链路照常（热键、遮罩、标注、贴图、托盘、钥匙串）。今晚只验过"探针能起、能读屏"，没验过产品 | **待真机走查**，是 REQ-007 的内容 |
| 假设 H4 | 自签身份签出来的壳在本机照样 `open` 得起、跑得住：`spctl -a -t exec` 判 rejected 只影响"从别处下载回来带隔离位"那条路，不影响本机自己构建的产物。**这条已由事实 13 闭合**——证书壳 `open` 起来、拿到单实例锁、托盘定档、`screens=2`，内容换了再重打包仍是 `screens=2`。`spctl` 那条 rejection 仍然成立，属发布链路（非目标，挂 P8） | 本机 2026-11-27 实测（事实 13）；起得来另有 `codesign --verify` 报 valid on disk + satisfies its Designated Requirement |

## 行为与验收

### REQ-001: 一条命令产出可运行的 .app

WHEN 开发者在仓库根执行打包命令（默认吃 `target/release/ice-translator`，可指定 `--bin` 与输出目录）THEN 系统 SHALL 产出 `IceTranslator.app/Contents/{Info.plist,MacOS/ice-translator}`，且 `open` 它能把应用起起来、日志里出现"取得单实例锁"。

产物内容只有外壳与二进制两样：开发工作区目录一个都不进（事实 9）。脚本必须是幂等的——重复执行覆盖上一份产物，不残留旧文件（旧二进制混在新壳里最难查）。

### REQ-002: 应用身份写死，改它要走改判

The app SHALL 使用 `CFBundleIdentifier = com.Filthy-ice.IceTranslator`，且这个字符串在本包内只有一处出处。

为什么算业务口径而不是技术细节：系统按这个字符串记屏幕录制授权，改了它等于把所有老用户那一行作废、要重勾一次（事实 6 已经把"身份变了授权就失效"演示过一遍）。所以后续要改必须 `revise` 重新评审，不许在脚本里顺手换。

### REQ-003: 版本只有一个出处

WHEN 打包 THEN `CFBundleShortVersionString` SHALL 等于 workspace `Cargo.toml` 的 `version`（现 `0.1.0`），`CFBundleVersion` 固定 `1`（Q-001 已定）；两处都不许在脚本里写死字面量。

理由同 `MIN_FULL_W` 那批常量的教训：两个出处一定会漂，漂了以后版本号就成了猜的。

### REQ-004: 打包形态下，权限是它自己的

WHEN 用户从打包产物启动应用 THEN 系统 SHALL 以本应用的身份回答屏幕录制权限，不再借用启动它的那个终端/宿主的授权。

验收是真机两问，缺一不可：① 「录屏与系统录音」列表里出现 `IceTranslator` 一行；② 把这一行关掉再触发截图，应用拿不到画面（对照事实 2：裸跑时关宿主以外没有任何开关能让它失败）。

### REQ-005: 权限关闭时那句话必须照着走得通

WHEN 一块屏都没拿到、且原因是没给屏幕录制权限 THEN 系统 SHALL 给出**在当前形态下真能操作**的一句话，包含：去哪儿（系统设置 → 隐私与安全性 → 录屏与系统录音）、做什么（找到本应用并打开）、之后要不要重开。

今晚的实测就是这条的反例：现有文案写"勾上本应用后重开一次"（`capture.rs:113-115`），而裸跑形态下列表里根本没有"本应用"——用户照着做只能卡住。文案改动要同时过 `explain()` 那条既有断言，不许只改一处留下两套口径。

边界：屏幕录制这项**不会弹系统框**（事实 5），所以"点一下就授权"这条路径在这台系统上不存在，不许在文案或代码里承诺它。

### REQ-006: 重打包导致授权失效时的口径

WHEN 应用启动后发现自己被判定为无屏幕录制权限，而用户声称已经勾过 THEN 文档 SHALL 写明救济是 `tccutil reset ScreenCapture com.Filthy-ice.IceTranslator` 后重开一次，并说明为什么需要它（adhoc 签名每次重编 cdhash 变，旧记录锁旧哈希，事实 6/7）。

应用与打包脚本都**不自动执行** `tccutil`：那是改用户的隐私设置，只能他自己在终端里敲。

**v0.2 更新（事实 11 落地后）**：证书签名接上之后，这条救济从"每次重打包都要"降为**只有第一次从 adhoc 换成证书那回**要——之后重打包不再作废授权。另外一条诚实账要记着：**面向用户的那句提示语里不许出现 `tccutil`**。运行时 `preflight` 对"从没给过"和"给过但签名对不上"返回的是同一个 false，分不出来，把清记录的命令塞进用户可见文案就是让他去做一件多半不需要做的事。救济只写进 `docs/`，给开发者看。

### REQ-007: 打包不改行为

无头测试全绿（当前 641 通过 / 2 ignored），clippy 干净；真机走查在打包形态下过一遍既有链路：全局热键进遮罩、拖框截图、标注八工具、贴图、托盘四项、设置读写、钥匙串取密钥。

正常路径之外要单列的异常：从 `/Applications` 起、从别处起（`~/Applications`）、以及从终端直接跑产物里的裸二进制——最后这一种会退回事实 2 的"蹭宿主"形态，权限表现和打包形态不一样，必须在文档里说明它不是产品用法。

### REQ-008: 停止条件

WHEN 真产品 `.app` 出现在列表里但关掉那一行后应用仍拿得到画面 THEN 说明还有第二条拿画面的路（子进程 `screencapture` 继承宿主授权那条），本包判定失败，退回评审重定范围——不许靠"反正平时能用"糊过去。

### REQ-009: 打包优先用本机自签身份，锚不住证书就当场失败

WHEN 打包 THEN 脚本 SHALL 先查 `security find-identity -v -p codesigning` 里有没有那张本机身份：有就用它签；签完 SHALL 回读 `codesign -d -r-`，**请求的是证书却读回一条锚 cdhash 的要求** THEN 打包 SHALL 失败退出——不许产出一个"看着签好了、下次重打包把用户授权静默作废"的壳。查不到那张身份时才退回 adhoc，且必须打印"这次是 adhoc"并指路怎么建身份，不许静默降级。

为什么把回读做成硬门禁而不是提醒：这一格失效的方式离故障有两层远（我重打包 → 他那条授权静默失效 → 他以为是代码写坏了），两天里已经为此来回两轮、多花约 40 分钟。让它在我这一侧当场红掉，比让他在真机上重试一轮便宜。

### REQ-010: 建身份这件事一次性、幂等、可撤销、密钥不进仓库

WHEN 开发者执行 `tools/setup_local_signing.sh` THEN 系统 SHALL 建出一张本机自签代码签名身份（有效期见 Q-005，只进登录钥匙串）并信任它用于代码签名。重复执行 SHALL 认出"身份已存在"直接退出，不叠加第二张；**只有证书没有私钥**那种半截状态 SHALL 自愈（删掉重建，别留一个 `find-identity` 列不出、看着像建好了的东西）。私钥与证书 SHALL NOT 落进仓库、也 SHALL NOT 留在临时目录以外的长期位置（临时目录退出即删）。撤销 SHALL 一条命令做得完（`security delete-identity`，写在脚本抬头注释里）。

这条脚本同样**不碰任何隐私设置**：`tccutil` 一个字符都不许出现——REQ-006 的口径对打包脚本和建身份脚本一视同仁，只能用户自己在终端敲。

## 未决问题

- **Q-001（已定，2026-11-25）**：`CFBundleVersion` 用固定 `1`。本包只解决"系统认不认得我们"，不解决发布节奏；发布物的版本策略挂在 P8。依据：探针用 `CFBundleVersion=1` 起得来、进得了 TCC（事实 3/4/6）。
- **Q-002（已定，2026-11-25）**：**`.icns` 后置**，本包不放。用户原话"那这个东西往后面放。不急。"后果见"非目标"最后一条，那条不是本包的缺陷，是本包明确让出去的一格；#51 的留白口径定稿后与图标文件一起补。
- **Q-003（已定，2026-11-25）**：权限提示**只改文案，不加"一键跳到那一格"的动作**。理由：这条包要结的是"身份"，不是"引导"；加动作等于新增一条用户可见的跳转行为，得单独定它在哪颗按钮上、点了以后遮罩要不要让位。文案先把今晚实测到的两个事实说准——列表里那一行只有打包形态才有、以及这项权限系统不弹框只能自己勾。要加跳转再 `revise`。
- Q-004（不阻塞）：打包脚本落 `tools/` 下用什么语言。按仓内既有习惯用 Python，自行处理。
- **Q-005（已定，2026-11-27）**：本机自签身份的口径——名字 `IceTranslator Local Code Signing`、RSA 2048、有效期 10 年、只进登录钥匙串、不进仓库、`--timestamp=none`（自签到苹果时间戳服务没有信任链，且打包不该依赖网络）。为什么不写进发布流程：这张证书只治"我这台开发机重打包作废授权"，发布物要的是真证书 + 公证，挂在 P8。撤销一句：`security delete-identity -c "IceTranslator Local Code Signing" ~/Library/Keychains/login.keychain-db`。

会改变业务验收的未知项由人决定；技术选型在授权范围内自行处理。

## 允许动作与停止条件

批准仅允许：本地写打包脚本、本地构建产物、改 `capture.rs` 的权限提示文案、跑无头测试与 clippy、把用法与救济写进 `docs/`。

v0.2 增补一项授权：**往登录钥匙串建那张本机自签身份**。这条原本写在"需要另外授权"里，用户 2026-11-27 给了话——原话"A方案，直接治本"，指的正是前一晚摆给他的 A 项（本机建自签代码签名证书、打包改用它签，代价是要动钥匙串）。点头只覆盖这一张开发身份；再往钥匙串里放别的东西仍要先问。

需要另外授权才做的两件事：① 把产物放进 `/Applications`（那台机器的共享目录，虽然实测可写）；② 任何 `tccutil` 调用——即便只是清我们自己造的探针记录，也先说一声。

事实推翻前提时记录 `SPEC_DEVIATION` 退回评审，不自行尝试替代业务写路径。特别是 H1/H3 任一条不成立，本包范围要重谈，不是"再试个变通写法"。

## 时间估算

- 开发：1.5–2.5 小时。脚本与签名 0.5–1h；`explain()` 文案与断言同步 0.5h；文档回写 0.5h。
- 验证：无头 0.3h（跑现成测试集，不新增重型测试）；真机走查一轮，需要用户在场。
- 外部等待：权限开关的开与关只能用户手，预计两次交互、每次 1–2 分钟；这段是等待，不算开发时间。
- 依据：今晚四发探针从零到拿到全部六条事实用了约 25 分钟，其中两次是环境因素（zsh 把 `log` 当内建、`/tmp` 位置导致面板渲染不出），这两坑本包实施期不会再踩。
