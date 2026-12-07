Change: CHG-023
Version: v0.1
Spec-Hash: a82eda83c189cf2e217f8cde08aa3ceb5fc210bb761da891b4095ecc6921fc8d

# Tasks（由 tasks.json 生成，勿直接修改）
- [x] T-001 扫描范围扩大到工作区可见文件：tools/sdd.py 新增 scan_targets(root)（git ls-files --cached --others --exclude-standard；非 git 工作区退化 rglob 并排除 .git/target/dist/.DS_Store 与符号链接），scan(root) 改用它并删除 SPEC_DIRS 目录白名单；approve/seal-plan/transition VERIFIED/accept/无参 validate 五条写路径改走同一个 gate_pass(root)，消掉原 require(not scan(root), '\n'.join(scan(root))) 的整仓双扫 | ice-translator | REQ-401
  Code/Test: tools/sdd.py
- [x] T-002 判定收成一个出处：tools/sdd.py 导出 text_findings(rel, content)、binary_findings(rel, data)、binary_note(rel, data) 三个函数，scan() 只做取文件＋分派，逐行规则命中只报 路径:行号:规则名 不打印被拦值 | ice-translator | REQ-401
  Code/Test: tools/sdd.py
- [x] T-003 词表脱明文：新增 codebase/gate-words.json（每条 {script,length,crc,hash16}，两条规则各自拆出拉丁整词与中文词条），tools/sdd.py 删除 SECRETS 里的两条明文词表正则、加 GATE_FILE 与 gate_index(root)，并新增 ./sdd gate list|add|drop <rule> [词] 子命令（只写摘要、只回显摘要前 8 位，空词与重复摘要拒绝） | ice-translator | REQ-402
  Code/Test: tools/sdd.py, codebase/gate-words.json
- [x] T-004 摘要匹配器与空表必拦：tools/sdd.py 的 match_words(line, index)——拉丁按连写整词小写查索引（[_] 计词内字符，与旧 \b 同语义），中文按 [一-鿿] 连续段做表内词长的定长滑窗，crc32 命中再用 sha256 前 16 位复核；词表缺文件/某规则为空/记录形状非法三类一律由 gate_index 随索引返回阻断项（词表文件缺失／词表为空（清空名单不等于放行）／有条目形状非法），scan() 据此直接红 | ice-translator | REQ-402
  Code/Test: tools/sdd.py, tests/test_secret_scan.py
- [x] T-005 形状规则收紧与测试夹具中性化：SECRETS 的 api-token 加占位前缀负向断言（test-/secret-/example-/dummy-/fake-/placeholder-），credential 值字符集去掉 .（消掉 ai.rs:75 形参自赋形状的误报）；config.rs 的 ai_endpoint_accepts_both_forms 两处 gateway.internal 串改 gateway.example.net，protect.rs 的 identity_roundtrip_keeps_every_byte 夹具邮箱域名改保留域 example.com；两处断言语义不动 | ice-translator | REQ-403
  Code/Test: tools/sdd.py, crates/ice-core/src/config.rs, crates/ice-providers/src/protect.rs
- [x] T-006 二进制从一律阻断改为形状命中才拦：tools/sdd.py 的 binary_findings 在原始字节上查私钥头与三条完整令牌形状（不用裸三字节判命中），binary_note 输出 路径 · 字节数 · sha256 前 12 位 的提示清单，cmd scan 单独打印该清单且不进 findings（assets/icon/icon-1024.png 据此可正常入库） | ice-translator | REQ-404
  Code/Test: tools/sdd.py, tests/test_secret_scan.py
- [x] T-007 暂存钩子与全仓扫描共用同一判定：tools/check_staged.py 去掉目录白名单（暂存区每个 ACMR 文件都过），仍用 git show :path 取字节（只在盘上删掉的旧内容照样被查），文本/二进制分派与判定全部改为调用 sdd 的 decode_text/text_findings/binary_findings，不再自行 import SECRETS 跑循环；.githooks/pre-commit 不改 | ice-translator | REQ-401, REQ-405
  Code/Test: tools/check_staged.py
- [x] T-008 机制回归测试：新增 tests/test_secret_scan.py（临时 git 仓用例：未 add 的 crates/x.rs 令牌必须被抓、被忽略目录不得报、非 git 工作区退化仍覆盖；合成词摘要表五组用例（整词命中、大小写不敏感、邻词与连写不误报、中文合成词嵌长句仍命中、清空表报阻断）；占位符与真实形状对照；二进制私钥头阻断与普通图片只出提示；staged 钩子端到端与 scan 同路径） | ice-translator | REQ-401, REQ-402, REQ-403, REQ-404, REQ-405
  Code/Test: tests/test_secret_scan.py
- [x] T-009 文档写清实况：docs/workflow.md 的敏感信息段改写为范围＝工作区可见文件＋暂存区（含 crates/ 与 tools/）、二进制字节级口径与提示清单、词表摘要存放与 ./sdd gate 维护入口、空表必拦、形状判据仍在代码里、仍是兜底不是完整 DLP；删除旧的"只检查 project/codebase/… 目录"口径句 | ice-translator | REQ-406
  Code/Test: docs/workflow.md, docs/05-dev-guide.md
