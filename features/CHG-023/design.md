Change: CHG-023
Version: v0.3
Spec-Hash: 65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

# CHG-023 · Design

## 实现方案

仓库 `ice-translator`，分支 `main`（按 `codebase/repositories.json` 登记）。本包只动**门禁工具、一份新增词表、两处测试夹具、文档、一份许可清单生成器与随包附带**，不碰任何生产行为。包尚未批准，故本节写函数/文件名而不写行号——行号以本包落地提交（待批队列新笔）为准，`tasks.json` 的 `code_refs` 指到文件。

命门有两处，都不是"加个循环"：

1. **两条路必须共用一个判定**。今天 `scan()`（`tools/sdd.py`）与提交钩子跑的 `tools/check_staged.py` 各写了一份"逐行跑 `SECRETS`"的循环，范围口径还不一样（后者只放行台账目录加 README/AGENTS）。本包抽出三个共用出口，两边都只调它们：
   - `text_findings(rel, content)` → 逐行规则命中（`路径:行号: 规则名`，永不打印被拦值）；
   - `binary_findings(rel, data)` → 字节级私钥头/令牌形状命中（阻断）；
   - `binary_note(rel, data)` → 未命中时的提示串（路径、字节数、`digest(data)[:12]`），**不进 findings**。
   `scan()` 只做"取文件清单＋调这三个出口"，`check_staged.py` 只做"取暂存清单＋调同样三个出口"。与 CHG-022 同一条教训：同一判据不许有两套数。
2. **词表脱明文后还得真的能拦住**。被拦词不能出现在仓里，也不能出现在测试里，所以匹配改成摘要表驱动；同时必须防住两件事——*清空名单＝静默放行*、*32 位摘要误伤邻词*。

模块落点：

| 落点 | 干什么 | 为什么在这里 |
|---|---|---|
| `codebase/gate-words.json`（新增） | `{"schema_version":1,"rules":{"third-party-brand":[…],"reverse-engineering":[…]}}`，每条 `{"script":"latin"\|"cjk","length":N,"crc":I,"hash16":"…"}` | 词表是**策略数据**，独立于代码才好增删；表里只有摘要，扫描它自己不命中 |
| `tools/sdd.py` 的 `GATE_FILE`＋`gate_index(root)` | 读表建索引：`{rule: {script: {length: {crc: {hash16}}}}}`；缺文件/某规则空/形状非法 ⇒ 随索引一并返回**阻断项文本**，`scan()` 直接红 | 装载一次、两个调用方共用；空表不能等于放行，必须让 `scan` 直接红 |
| `tools/sdd.py` 的 `match_words(line, index)` | 拉丁：`[A-Za-z][A-Za-z0-9_]*[A-Za-z0-9]` 取连写整词，小写后按长度查索引（`_` 算词内字符，故 `dyld_*` 那条接口名是一个整词，而 `foo_zzmarkq_bar` 不等于 `zzmarkq`——与旧 `\b…\b` 同语义）；中文：`[一-鿿]{2,}` 取连续段，对表内出现的词长做定长滑窗，crc 命中再用 sha256 前缀复核才判 | 全仓 9,361,371 字符／112 万汉字实测：滑窗＋crc 索引整轮 <0.6 秒，不需要额外的明文首字预筛（预筛等于漏一点明文） |
| `tools/sdd.py` 的 `SECRETS` | 删掉两条含明文词的规则，只留 8 条**形状**规则（私钥头、令牌、凭据、内网 IP、内网域名、邮箱、手机号，以及"`otool` 带参数"的调用形状）；`api-token` 加占位前缀负向断言 `(?!test-\|secret-\|example-\|dummy-\|fake-\|placeholder-)`；`credential` 的值字符集去掉 `.` | 去掉 `.` 后，`ai.rs:75` 那处形参自赋最长只能配到 7 个字符（不足 12）⇒ 不再误报；`eyJ…` 这类真凭据首段仍远超 12 ⇒ 不削弱。"`otool` 带参数"是形状不是专名，留在代码里；`dyld_*` 那条接口名是过程标记词，进摘要表 |
| `tools/sdd.py` 的 `scan(root)` | 文件清单改 `git ls-files --cached --others --exclude-standard`（与 `fingerprint()` 同一集合）；非 git 工作区退化 `rglob('*')` 排除 `.git/target/dist/.DS_Store` 与符号链接；文本走 `text_findings`，含空字节走 `binary_findings`＋`binary_note` | 用 `--others` 才能抓到"新写的、还没 `git add`"的泄漏；用 `--exclude-standard` 才能不把他本机真截图（`assets/samples/`）与路径映射（`.sdd/`）卷进来 |
| `tools/sdd.py` 的 `scan_targets(root)`（新增小函数） | 只负责给出 `(rel, bytes)` 迭代器，供 `scan()` 与测试复用 | 范围口径只有一处出处，测试直接断言这个集合，不再复制一份 git 命令行 |
| `tools/sdd.py` 的 `cmd == 'scan'`／`validate`（无 id） | 打印 findings 后 `require(not findings)`，另打印二进制提示清单；`validate` 里把重复的 `scan(root)` 收成一次调用 | 现在 `require(not scan(root), '\n'.join(scan(root)))` 会把全仓扫两遍（判断一遍、拼消息一遍），范围扩大后白白翻倍 |
| `tools/sdd.py` 的 `gate` 子命令 | `gate list` 打印规则／词长／条数；`gate add --rule R TERM` 追加摘要（空词、纯空白、重复摘要拒）；`gate drop --rule R TERM` 按摘要删除；写盘走 `write()` | 维护入口不产生明文；删空后由"空表必拦"接手，风险留在明处而不是藏进绿灯 |
| `tools/check_staged.py` | 去掉目录白名单，暂存区每个 `ACMR` 文件都过；`git show :path` 取字节后按是否含空字节分派到 `text_findings`/`binary_findings`；只从 `sdd` 导入这三个出口，不再导入 `SECRETS` 与 `SPEC_DIRS` | 暂存区是"即将公开"的最后一道，只挑台账目录等于给代码开了后门；断掉导入才不会各自长出一套规则 |
| `crates/ice-core/src/config.rs` 的 `ai_endpoint_accepts_both_forms` | 两处同串 `…gateway.internal…` 换成 `…gateway.example.net…` | 该测试只验"已是完整路径时原样拼接"，换域名不动断言语义；`internal` 结尾是内网主机形状，按形状拦它没有讨论余地 |
| `crates/ice-providers/src/protect.rs` 的 `identity_roundtrip_keeps_every_byte` | 夹具里的邮箱域名换成保留域 `example.com` | 该测试验"逐字节还原"，邮箱域名不参与断言；`example.com` 是邮箱规则白名单内的保留域 |
| `tests/test_secret_scan.py`（新增） | 门禁机制回归（`tests/` 是本仓 Python 测试目录，与 `tests/test_workflow.py` 并列） | 门禁的回归必须独立于真实词表内容，否则改词表等于改测试 |
| `docs/workflow.md` 的敏感信息段 | 改写为实况：范围（工作区可见文件＋暂存区，含 `crates/` 与 `tools/`）、二进制口径、词表摘要化与 `./sdd gate` 入口、空表必拦、`otool` 带参数这类形状判据仍在代码里 | 旧句"检查 project、codebase、features… 的文本"是当前唯一的范围说明，留着就是假安心 |
| `tools/third_party_notices.py`（新增） | 按 `Cargo.lock` 生成／校验 `THIRD_PARTY_NOTICES.md`（范围、去重、退出码见 REQ-407） | 清单是发布义务：必须可复现、防漂移，不靠手抄 |
| `THIRD_PARTY_NOTICES.md`（新增，生成物） | 表头说明＋crate 表＋许可全文 | 随仓入库，发布包从这里取 |
| `tools/sdd.py` 的 `VERBATIM_EXEMPT` 与 `history_findings()`／`scan-history` | 见 REQ-407、REQ-408 | 豁免与历史扫描都只有一个出处，`scan()` 与钩子共用 |
| `tools/package_app.py` 的 `copy_notices()` | 签名前把清单复制进 `.app/Contents/Resources/`，`verify()` 回读比对 | 签完再放文件等于白签 |
| `tests/test_third_party_notices.py`（新增） | 清单完整性、随包附带、豁免边界 | 与 `tests/test_secret_scan.py` 并列 |

**关键约束**：形状类规则只收紧不放宽（占位符豁免限定在明确前缀，绝不用"删掉整条规则"消误报）；测试与台账一律用**合成词**；不改 `crates/` 的生产代码路径；不 push、不自批 accept；历史重写只按用户单独裁定在仓库外完成（已于 2026-12-08 执行）。

## REQ-401 实现与验证

`scan_targets(root)`：先试 `git -C root ls-files --cached --others --exclude-standard -z`，`returncode != 0`（`init` 出来的裸工作区、以及 `tests/test_workflow.py` 里 root 非 git 的夹具）时退化为 `root.rglob('*')` 并跳过 `.git`、`target`、`dist`、`.DS_Store`、符号链接。`scan(root)` 对每个 `(rel, data)`：含空字节 ⇒ `binary_findings` + `binary_note`；否则 `text_findings`。词表文件本身落在 `codebase/`（属于扫描范围）且只存摘要，由 `tests/test_secret_scan.py::test_word_table_is_self_clean` 用真表跑真规则自证零命中。

验证：V-001（临时 git 仓：`crates/x.rs` 未 `git add` 也须报；被忽略的 `target/x.rs` 不得报；`docs/` 与 `project/` 各放一条同样报，证明白名单不残留）；V-002（本仓在新范围下 `./sdd scan` 零阻断）。

## REQ-402 实现与验证

`gate_index(root)` 从 `codebase/gate-words.json` 建 `{rule: {script: {length: {crc: {hash16}}}}}`，返回 `(index, problems)`；`match_words(line, index)` 对拉丁整词（小写归一）与中文连续段的 2–4 字滑窗分别查索引，crc 命中后必须再用 sha256 前缀复核才判命中（防 32 位摘要撞车误伤邻词）。装载失败（缺文件）、某规则条数为 0、或某条记录字段形状非法时，`gate_index()` 把这三类写成阻断项随索引返回，`scan()` 随即产出 `codebase/gate-words.json: <规则> 词表文件缺失／词表为空（清空名单不等于放行）／有条目形状非法`——**清空名单不会让门禁变绿，只会让它变红**。文本／二进制的分界同样只有一个出处：`decode_text(data)`（含空字节或解不出 UTF-8 即按二进制），`scan()` 与 `check_staged.py` 都调它，不能靠 `UnicodeDecodeError` 兜——NUL 本身是合法 UTF-8。

`./sdd gate add --rule R TERM` 在内存里把明文算成 `{"script","length","crc","hash16"}` 再落盘：明文不写文件、不打日志（各子命令只回显摘要前 8 位）；空串、纯空白、摘要重复一律拒；`script` 由词面自动判定（含 CJK ⇒ cjk，否则 latin，两者混合拒收以防含糊词条）。机制回归全部用**合成词**：测试临时写一张只含合成词摘要的表（在临时目录，不碰仓内表），断言整词命中、大小写不敏感、邻词与子串不误报、中文合成词嵌在长句里仍命中、清空后报阻断。真实产品名因此永不需要出现在测试或台账文本里。

验证：V-001（合成词表五组用例＋空表必拦）；V-003（结构核查，与 V-001 互为第二人视角：品牌那条含明文的规则已从 `SECRETS` 移除、`SECRETS` 里没有任何正则含中文字符、共 8 条形状规则、`codebase/gate-words.json` 两条规则齐全且条数不低于下限（品牌 6／过程 12）、记录字段形状合法、每条规则同时有拉丁与中文词）。

## REQ-403 实现与验证

`api-token` 加负向断言：`sk-` 之后不得紧跟 `test-`/`secret-`/`example-`/`dummy-`/`fake-`/`placeholder-`；`credential` 的值字符集由 `[A-Za-z0-9+/_.-]` 收成 `[A-Za-z0-9+/_-]`。两处夹具（`config.rs` 的内网域名字符串、`protect.rs` 的邮箱）换成保留域，断言不动。豁免是**按形状**而非按位置：没有"测试目录免检"这种口子，同样的占位串写进生产码也不报、但真实形状写进测试一样报——`tests/test_secret_scan.py::test_placeholder_shapes_and_real_shapes` 把 5 个占位前缀（零命中）与 4 个真实形状（全命中）、以及 `password=`/`api_key=` 的真假对照钉在一起。

验证：V-001（占位符与真实形状对照）；V-002（本仓现状：四处测试夹具在新口径下不再报红）；V-004（`cargo test --workspace` 基线 927 passed 不因夹具改动回退）。

## REQ-404 实现与验证

含空字节的文件不再一律阻断：`binary_findings(rel, data)` 在原始字节上跑私钥头与三条**完整形状**的令牌（不用裸 `sk-` 三字节判命中，否则 848,177 字节的 PNG 有实打实的巧合概率），命中即为阻断项；未命中则 `binary_note(rel, data)` 产出 `路径 · 字节数 · sha256 前 12 位`，由 `cmd == 'scan'` 单独打印成"二进制待人工核对"清单——不进 findings，因此 `validate`／`seal-plan`／`transition VERIFIED`／`accept` 的 `require(not scan(root))` 不会被它拦下。清单带摘要，使"这次核过的是这张图"与"下次换了一张图"可区分。

验证：V-001（合成含私钥头的字节流必须阻断；普通 PNG 头字节流必须只出提示、`scan` 仍零阻断）。

## REQ-405 实现与验证

`tools/check_staged.py` 删掉那行目录白名单（`path.startswith(...)` 与 `README.md`/`AGENTS.md` 特判），暂存区 `--diff-filter=ACMR` 的**每一个**文件都过；取字节仍用 `git show :path`（只在盘上删掉、暂存区还留着的旧内容照样被查，`tests/test_workflow.py:232` 那条既有夹具用例继续锁这一点），判定一律交给从 `sdd` 导入的三个出口。`.githooks/pre-commit` 不动（仍是 `python3 -B tools/check_staged.py` 加 `./sdd validate --offline`），扩大的是这两个命令各自的覆盖面。

验证：V-001 的钩子端到端用例（临时 git 仓：把真实形状令牌写进 `crates/x.rs` 并 `git add` ⇒ `staged_findings` 必须报该路径；同文件改成中性内容 ⇒ 必须零命中）。

## REQ-406 实现与验证

`docs/workflow.md` 的敏感信息段按实况重写：范围（工作区可见文件＋暂存区，含 `crates/` 与 `tools/`）、二进制口径（形状命中即拦、其余进提示清单）、词表位置与 `./sdd gate` 维护入口、空表必拦，并保留"它是兜底不是完整 DLP"。旧句"检查 project、codebase、features、quick、incidents、templates、skills、docs、examples 的文本"必须不再出现。

验证：V-005（业务确认：用户核对改造后的门禁实况是否满足"所有提交的文件都要检查"，并给 Q-001（历史里未推笔的旧明文）与是否另起 NOTICE 包定方向）。

## REQ-407 实现与验证

`tools/third_party_notices.py`：两次 `cargo metadata --format-version 1 --locked --offline --filter-platform <aarch64-apple-darwin | x86_64-apple-darwin>` 取并集；工作区成员＝`source` 为空的包；沿 `resolve.nodes[].deps` 中 `dep_kinds` 不含 `dev` 的边求可达闭包（拿不到 `resolve` 时退化为"锁文件里所有非成员包"，宁多勿漏）。每个 crate 取 `license`、`repository`、`manifest_path` 所在目录及一层子目录下的许可文件（名字里带 `licen[cs]e`、`copying`、`copyright`、`notice`、`unlicense`、`patents`、`ofl`、`ufl` 字样的非代码文件，名字本身叫 `licenses` 一类的子目录整个都算，外加 `license_file` 指向的文件）；上游源码包里没放许可文件的组件只列其声明的许可标识，生成器把"只有声明、全表没有任何组件附全文"的许可标识打到输出与表头里，供人工补；文本按归一化后的内容摘要去重，依次编号为 `L1…Ln`，每份全文放在一个围栏代码块里（围栏长度取"全文里最长反引号串＋1，至少 4"）。非 UTF-8 的许可文件按 Latin-1 无损转码后收录。输出固定表头说明（生成物、勿手改、重生成命令、范围口径含构建期依赖），表格按 crate 名排序。`--check` 重生成到内存与仓内文件逐字节比对。退出码：0 通过；1 清单与锁文件不一致；2 有 crate 既无许可标识又无许可文件。

`tools/sdd.py` 加一张按路径的豁免表 `VERBATIM_EXEMPT = {'THIRD_PARTY_NOTICES.md': ('email', 'phone-cn')}`，`text_findings` 对命中的路径跳过这两条规则——`scan()` 与提交钩子共用这个出口，所以两条路一致。豁免只有这一行常量，不许在别处再开按位置的口子。

`tools/package_app.py` 加 `copy_notices(bundle)`：源文件缺失即退出并提示重生成命令；复制到 `Contents/Resources/THIRD_PARTY_NOTICES.md`；`package()` 在写完 `Info.plist` 之后、`codesign` 之前调用；`verify()` 回读比对。

验证：V-006（`--check` 通过，证明清单与锁文件一致、无缺许可信息的 crate）；V-007（表格含内置字体 crate `epaint_default_fonts` 且指向存在的全文锚点——它随二进制分发、负有附文本义务；根证书 crate 不在 macOS 发布图内、不在清单里；每个 crate 行许可标识非空、随包复制逐字节相同、缺源文件非零退出、复制先于签名）；V-001 新增豁免用例（同一行联系方式写在清单文件里不报、写在别的文件里照报；清单文件里出现私钥头照报）。

## REQ-408 实现与验证

`tools/sdd.py` 加 `history_findings(root, index)`：`git rev-list --objects --all` 给出对象与路径（提交说明另按 `git log --format=%H%x00%B%x00%x02 --all` 取），blob 用 `cat-file --batch` 逐个取字节，过 `decode_text` 的才跑 `match_words`；提交说明按行跑同一函数。CLI 加只读子命令 `scan-history`（与 `scan` 同列，不进写锁），打印命中清单并 `require(not findings)`。性能口径：本仓 335 笔提交、约 2081 个 blob，全量一遍应在数秒内完成；超过 30 秒即停下报告耗时。

验证：V-008（本仓全历史零命中）；V-001 新增用例（临时 git 仓里先把一个合成词写进文件提交、再在下一笔删掉——`scan()` 为空而 `history_findings` 必须报出该路径；提交说明里写合成词也要报；干净历史返回空）。

## 影响与回滚

涉及文件：`tools/sdd.py`、`tools/check_staged.py`、`tests/test_secret_scan.py`（新增）、`codebase/gate-words.json`（新增）、`crates/ice-core/src/config.rs`（一处测试夹具、两处同串）、`crates/ice-providers/src/protect.rs`（一处测试夹具）、`docs/workflow.md`，以及 `tests/test_third_party_notices.py`（新增）、`tools/third_party_notices.py`（新增）、`THIRD_PARTY_NOTICES.md`（新增，生成物）、`tools/package_app.py`，以及台账 `features/CHG-023/`。

兼容性：无配置项、无数据迁移、无依赖变化；`./sdd` 子命令新增 `gate`，其余不变。**副作用要说清**：改动落在 `tools/` 与 `crates/`，这两处不在指纹排除的台账名单（`LEDGER`）内 ⇒ `tree_hash` 变化 ⇒ CHG-021 的 8 条与 CHG-022 的 4 条已录证据按引擎规则一并过期，须在新基线下重跑 `check`／重 `record`（正是用户 2026-12-07「有必要的话就重新计算然后审批」那一句）。本次一并把 CHG-022 台账里两处已过期的说法（`tasks.json` T-005 与 `traceability.json` V-004 note 里那句"本轮不 record"）改成实况：走 `replan → seal-plan → IMPLEMENTING → 重跑证据`，不改它的 spec 正文、不动批准哈希。 v0.2 又动了 `tools/`、`tests/` 与根目录清单 ⇒ CHG-021（8 条）与 CHG-022（4 条）证据再过期一次，同样在新基线下重跑重录。

回滚条件：新范围把某个**真实**内容误判成阻断且中性化解决不了（停止条件 1）；或 `./sdd validate` 相对基线明显变慢超过 3 倍（停止条件 3，基线耗时在落地时实测登记）。回滚方法：`git revert` 本包提交即可——形状规则只收紧未放宽、词表是新增文件、夹具只换假字符串，回滚不留半截状态；证据重跑属台账，revert 后 CHG-021/022 回到旧 `tree_hash` 自然自洽。

## 验证层次

本地无头三条：`python3 -B tests/test_secret_scan.py`（新写的机制回归，覆盖 REQ-401~405 的判定与范围）、`./sdd scan`（本仓在新范围下零阻断）、`python3 -c` 结构核查（`SECRETS` 与词表的分工落地且条数不缩水）。全仓 `cargo test --workspace` 确认夹具改动不让 927 passed 基线回退。真机/业务一格：用户核对门禁实况与 Q-001 历史边界后 `record`（`BUSINESS_CONFIRMED`，无 command，按引擎规则只能手工登记）。既有 `python3 -B tests/test_workflow.py` 与 `./sdd validate` 一并跑绿作为不收窄的护栏，不单列验证条目。
