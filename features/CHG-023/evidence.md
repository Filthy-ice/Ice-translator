Change: CHG-023
Version: v0.3
Spec-Hash: 65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-12-07T11:05:07+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0001-V-001.txt；Spec：a82eda83c189cf2e217f8cde08aa3ceb5fc210bb761da891b4095ecc6921fc8d

- 2026-12-07T11:05:09+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0002-V-002.txt；Spec：a82eda83c189cf2e217f8cde08aa3ceb5fc210bb761da891b4095ecc6921fc8d

- 2026-12-07T11:05:10+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0003-V-003.txt；Spec：a82eda83c189cf2e217f8cde08aa3ceb5fc210bb761da891b4095ecc6921fc8d

- 2026-12-07T11:05:18+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0004-V-004.txt；Spec：a82eda83c189cf2e217f8cde08aa3ceb5fc210bb761da891b4095ecc6921fc8d

- 2026-12-08T05:23:23+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0005-V-001.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:25+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0006-V-002.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:25+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0007-V-003.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:34+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0008-V-004.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:35+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tools/third_party_notices.py", "--check"] exit=0；附件：evidence/0009-V-006.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:36+00:00 V-007 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_third_party_notices.py"] exit=0；附件：evidence/0010-V-007.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:48+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan-history"] exit=0；附件：evidence/0011-V-008.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:23:58+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-08 逐条答复：覆盖面「是的」；未推历史里的旧词按裁定在仓库外演练核对后重写（正常推送即可）；第三方许可清单并入本包（REQ-407）；附件：evidence/0012-V-005.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:41+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0013-V-001.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:43+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0014-V-002.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:43+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0015-V-003.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:47+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0016-V-004.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:48+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tools/third_party_notices.py", "--check"] exit=0；附件：evidence/0017-V-006.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:53:48+00:00 V-007 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_third_party_notices.py"] exit=0；附件：evidence/0018-V-007.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:54:01+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan-history"] exit=0；附件：evidence/0019-V-008.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-08T05:55:12+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-08 逐条答复：覆盖面「是的」；未推历史里的旧词按裁定在仓库外演练核对后重写（正常推送即可）；第三方许可清单并入本包（REQ-407）；附件：evidence/0020-V-005.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:02+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0021-V-001.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:05+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0022-V-002.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:23+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0023-V-003.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:27+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0024-V-004.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:28+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tools/third_party_notices.py", "--check"] exit=0；附件：evidence/0025-V-006.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:29+00:00 V-007 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_third_party_notices.py"] exit=0；附件：evidence/0026-V-007.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:57:48+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan-history"] exit=0；附件：evidence/0027-V-008.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T05:58:35+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-08 逐条答复：覆盖面「是的」；未推历史旧词按裁定仓库外演练核对后重写（正常推送即可）；第三方许可清单并入本包（REQ-407）——CHG-024 v0.4 挪树基线后 replan 重封，按新计划哈希重落，答复未变；附件：evidence/0028-V-005.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:47+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0029-V-001.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:50+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0030-V-002.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:50+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0031-V-003.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:54+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0032-V-004.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:56+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tools/third_party_notices.py", "--check"] exit=0；附件：evidence/0033-V-006.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:04:57+00:00 V-007 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_third_party_notices.py"] exit=0；附件：evidence/0034-V-007.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:05:12+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan-history"] exit=0；附件：evidence/0035-V-008.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:05:26+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-08 逐条答复：覆盖面「是的」；未推历史旧词按裁定仓库外演练核对后重写（正常推送即可）；第三方许可清单并入本包（REQ-407）——CHG-024 v0.5 再挪树基线后 replan 重封，按新计划哈希重落，答复未变；附件：evidence/0036-V-005.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:29+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_secret_scan.py"] exit=0；附件：evidence/0037-V-001.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:32+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0038-V-002.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:32+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "-c", "import json,re,sys; sys.path.insert(0,'tools'); import sdd; cjk=re.compile('[\\u4e00-\\u9fff]'); words={'third-party-brand','reverse-engineering'}; assert not (words & set(sdd.SECRETS)), '含明文词的表驱动规则仍留在 SECRETS 里'; assert len(sdd.SECRETS)==8, len(sdd.SECRETS); assert not [k for k in sdd.SECRETS if cjk.search(sdd.SECRETS[k].pattern)], '形状规则里仍留有中文明文词'; t=json.load(open('codebase/gate-words.json')); floors={'third-party-brand':6,'reverse-engineering':12}; assert set(t['rules'])==set(floors), sorted(t['rules']); assert all(len(x['hash16'])==16 and x['length']>0 and isinstance(x['crc'],int) for r in t['rules'] for x in t['rules'][r]), '摘要记录形状非法'; assert all(len(t['rules'][r])>=floors[r] and {'latin','cjk'}<={x['script'] for x in t['rules'][r]} for r in floors), {r:len(t['rules'][r]) for r in floors}; docs=open('docs/workflow.md').read(); assert 'gate-words.json' in docs and './sdd gate' in docs, '文档未写新口径'; assert not re.search('检查 project、codebase', docs), '旧范围口径仍在文档里'; print('形状规则 8 条无明文词；词表', {r:len(t['rules'][r]) for r in floors}, '条；文档已写实况')"] exit=0；附件：evidence/0039-V-003.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:35+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "cargo test --workspace"] exit=0；附件：evidence/0040-V-004.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:37+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tools/third_party_notices.py", "--check"] exit=0；附件：evidence/0041-V-006.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:39+00:00 V-007 **passed** VERIFIED_CODE/local
  argv=["python3", "-B", "tests/test_third_party_notices.py"] exit=0；附件：evidence/0042-V-007.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:11:53+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan-history"] exit=0；附件：evidence/0043-V-008.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee

- 2026-12-11T06:12:04+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  用户 2026-12-08 逐条答复：覆盖面「是的」；未推历史旧词按裁定仓库外演练核对后重写（正常推送即可）；第三方许可清单并入本包（REQ-407）——CHG-024 v0.6 再挪树基线后 replan 重封，按新计划哈希重落，答复未变；附件：evidence/0044-V-005.txt；Spec：65935baa1c04776795c5fc5891bfeedb1fceeebe31164b3cc8fc25f37e3147ee
