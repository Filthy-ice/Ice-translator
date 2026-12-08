"""CHG-023 门禁机制回归：范围、摘要词表、占位符口径、二进制分档、暂存钩子。

全程只用**合成词**与拼接出来的假令牌——仓内真实词表内容不进测试，
否则测试文件自己就成了被拦对象（台账里同样受这条纪律约束）。
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
import sdd
from check_staged import staged_findings

# 合成词条：只在本文件内存活，写进临时词表的是它的摘要，不是它本身。
LATIN = 'zzmarkq'
CJK = '合成词条'
TOKEN = 'sk-' + 'a' * 30


def word_entry(word):
    return sdd.gate_term(word)


def synthetic_table(latin=LATIN, cjk=CJK):
    rules = {}
    for rule in sdd.GATE_RULES:
        rules[rule] = [entry for entry in (word_entry(latin) if latin else None,
                                           word_entry(cjk) if cjk else None) if entry]
    return {'schema_version': 1, 'note': 'test table (digests only)', 'rules': rules}


class Workspace(unittest.TestCase):
    """临时工作区：可选 git 仓库，词表默认换成只含合成词的摘要表。"""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'ws'
        sdd.init(self.root)
        self.table = self.root / sdd.GATE_FILE
        self.write_table(synthetic_table())

    def write_table(self, doc):
        sdd.write(self.table, doc)

    def put(self, rel, text):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def git(self, *args):
        env = dict(os.environ, GIT_AUTHOR_NAME='t', GIT_AUTHOR_EMAIL='t@example.com',
                   GIT_COMMITTER_NAME='t', GIT_COMMITTER_EMAIL='t@example.com')
        return subprocess.run(['git', '-C', str(self.root), *args], check=True,
                              capture_output=True, env=env).stdout

    def cli(self, *args, code=0):
        r = subprocess.run([sys.executable, '-B', str(ROOT / 'sdd'), '--root', str(self.root), *args],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, code, r.stderr + r.stdout)
        return r


class Scope(Workspace):
    def test_untracked_new_file_is_covered_without_git(self):
        # 非 git 工作区：退化全树遍历，crates/ 与 tools/ 与 docs/ 都在范围内
        self.put('crates/ice-app/src/leak.rs', f'const K: &str = "{TOKEN}";\n')
        self.put('tools/leak.py', f'KEY = "{TOKEN}"\n')
        self.put('docs/leak.md', f'参考 {LATIN} 的做法\n')
        findings = sdd.scan(self.root)
        self.assertIn('crates/ice-app/src/leak.rs:1: api-token', findings)
        self.assertIn('tools/leak.py:1: api-token', findings)
        self.assertIn('docs/leak.md:1: third-party-brand', findings)

    def test_git_scope_includes_untracked_and_skips_ignored(self):
        self.git('init', '-q', '-b', 'main')
        (self.root / '.gitignore').write_text('/target/\n')
        self.put('target/generated.rs', f'const K: &str = "{TOKEN}";\n')
        self.put('crates/new_untracked.rs', f'const K: &str = "{TOKEN}";\n')
        findings = sdd.scan(self.root)
        self.assertIn('crates/new_untracked.rs:1: api-token', findings)
        self.assertFalse(any('target/generated.rs' in f for f in findings), findings)

    def test_targets_match_fingerprint_collection(self):
        self.git('init', '-q', '-b', 'main')
        (self.root / '.gitignore').write_text('/target/\n')
        self.put('target/ignored.rs', 'x\n')
        self.put('crates/tracked.rs', 'fn main() {}\n')
        listed = {p.relative_to(self.root).as_posix() for p in sdd.scan_targets(self.root)}
        expected = {name for name in sdd.git(self.root, 'ls-files', '-z', '--cached',
                                             '--exclude-standard', '--others').decode().split('\0') if name}
        self.assertIn('crates/tracked.rs', listed)
        self.assertFalse(any(rel.startswith('target/') for rel in listed), sorted(listed)[:5])
        self.assertEqual(listed, {rel for rel in expected if (self.root / rel).is_file()})

    def test_value_never_printed(self):
        self.put('project/private.md', f'endpoint = "https://x.example/v1" key={TOKEN}\n')
        r = self.cli('scan', code=2)
        self.assertNotIn(TOKEN, r.stderr)
        self.assertIn('api-token', r.stderr)


class WordTable(Workspace):
    def test_synthetic_latin_word_matches_whole_word_only(self):
        index, problems = sdd.gate_index(self.root)
        self.assertEqual(problems, [])
        cases = [(f'compare {LATIN} and others', True),
                 (f'compare {LATIN.upper()} and others', True),
                 (f'compare {LATIN}s and others', False),
                 ('compare foo_zzmarkq_bar and others', False),
                 (f'path/{LATIN}.app/Contents', True)]
        for line, hit in cases:
            with self.subTest(line=line):
                self.assertEqual('third-party-brand' in sdd.match_words(line, index), hit)

    def test_synthetic_cjk_word_matches_inside_long_sentence(self):
        index, _ = sdd.gate_index(self.root)
        hit = '这一版把工具栏做成悬浮态，参考了合成词条那套做法，再看框选。'
        miss = '这一版把工具栏做成悬浮态，再看框选与词条合成顺序。'
        self.assertIn('reverse-engineering', sdd.match_words(hit, index))
        self.assertEqual(sdd.match_words(miss, index), [])

    def test_missing_table_blocks(self):
        self.table.unlink()
        findings = sdd.scan(self.root)
        self.assertTrue(any('词表文件缺失' in f for f in findings), findings)

    def test_empty_rule_blocks_instead_of_passing(self):
        for rule in sdd.GATE_RULES:
            with self.subTest(rule=rule):
                doc = synthetic_table()
                doc['rules'][rule] = []
                self.write_table(doc)
                findings = sdd.scan(self.root)
                self.assertTrue(any(rule in f and '词表为空' in f for f in findings), findings)

    def test_malformed_entry_blocks(self):
        for row, marker in (({'script': 'latin', 'length': 7}, '缺少'),
                            ({'script': 'latin', 'length': 7, 'crc': 'x', 'hash16': 'short'}, '形状非法'),
                            ({'script': 'voice', 'length': 7, 'crc': 1, 'hash16': '0' * 16}, '形状非法')):
            with self.subTest(row=row):
                doc = synthetic_table()
                doc['rules']['third-party-brand'] = [row]
                self.write_table(doc)
                findings = sdd.scan(self.root)
                self.assertTrue(any(marker in f for f in findings), findings)

    def test_gate_cli_round_trip_keeps_plaintext_off_disk(self):
        word = 'brandnewzz'
        digest = word_entry(word)['hash16']
        self.cli('gate', 'add', 'third-party-brand', word)
        self.assertNotIn(word, self.table.read_text())
        self.assertIn(digest, self.table.read_text())
        index, _ = sdd.gate_index(self.root)
        self.assertIn('third-party-brand', sdd.match_words(f'see {word} here', index))
        self.cli('gate', 'add', 'third-party-brand', word, code=2)
        self.cli('gate', 'add', 'third-party-brand', '   ', code=2)
        self.cli('gate', 'add', 'third-party-brand', '中mixed文', code=2)
        self.cli('gate', 'drop', 'third-party-brand', 'never-added', code=2)
        self.cli('gate', 'drop', 'third-party-brand', word)
        index, _ = sdd.gate_index(self.root)
        self.assertEqual(sdd.match_words(f'see {word} here', index), [])
        out = self.cli('gate', 'list', 'third-party-brand').stdout
        self.assertNotIn(word, out)

    def test_word_table_is_self_clean(self):
        # 真表（含真实词条的摘要）扫自己必须零命中：表里没有明文可被拦
        index, problems = sdd.gate_index(ROOT)
        self.assertEqual(problems, [])
        findings = sdd.text_findings(sdd.GATE_FILE, (ROOT / sdd.GATE_FILE).read_text(), index)
        self.assertEqual(findings, [])


class Shapes(Workspace):
    def test_placeholder_prefixes_are_not_tokens(self):
        for prefix in ('test', 'secret', 'example', 'dummy', 'fake', 'placeholder'):
            line = f'let key = "sk-{prefix}-' + '7' * 20 + '";'
            with self.subTest(prefix=prefix):
                self.assertEqual(sdd.text_findings('f.rs', line, {}), [])

    def test_real_shapes_still_hit(self):
        cases = [('token', f'"sk-{"c" * 24}"'), ('github', f'"ghp_{"d" * 32}"'),
                 ('aws', f'"AKIA{"E" * 16}"'), ('key', '"-----BEGIN OPENSSH ' + 'PRIVATE KEY-----"')]
        for name, line in cases:
            with self.subTest(name=name):
                self.assertTrue(sdd.text_findings('f.rs', line, {}), line)

    def test_credential_assignment_true_and_false(self):
        hit = 'password' + ' = "Tr0ub4dorand3x"'
        code_shape = 'api_key: api_key.into(),'
        redacted = 'password = "[REDACTED]"'
        template = 'api_key: &str = <from env>'
        self.assertTrue(sdd.text_findings('a.rs', hit, {}))
        self.assertEqual(sdd.text_findings('a.rs', code_shape, {}), [])
        self.assertEqual(sdd.text_findings('a.rs', redacted, {}), [])
        self.assertEqual(sdd.text_findings('a.rs', template, {}), [])

    def test_verbatim_exemption_is_path_and_rule_scoped(self):
        # 邮箱与手机号字面量一律运行时拼接：测试文件自己不得携带真实形状
        mail = 'mail' + '@x.io'
        phone = '13' + '800138000'
        key_head = '"-----BEGIN OPENSSH ' + 'PRIVATE KEY-----"'
        index, _ = sdd.gate_index(self.root)
        self.assertEqual(sdd.text_findings('THIRD_PARTY_NOTICES.md', mail, index), [])
        self.assertEqual(sdd.text_findings('THIRD_PARTY_NOTICES.md', phone, index), [])
        self.assertEqual(sdd.text_findings('docs/x.md', mail, index), ['docs/x.md:1: email'])
        self.assertEqual(sdd.text_findings('THIRD_PARTY_NOTICES.md', key_head, index),
                         ['THIRD_PARTY_NOTICES.md:1: private-key'])


class Binary(Workspace):
    def test_private_key_bytes_block(self):
        path = self.root / 'assets' / 'bad.bin'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b'\x00\x01-----BEGIN RSA ' + b'PRIVATE KEY-----\n' + b'\xff' * 64)
        findings = sdd.scan(self.root)
        self.assertIn('assets/bad.bin: binary: private-key', findings)

    def test_token_bytes_block_but_bare_prefix_does_not(self):
        path = self.root / 'assets' / 'token.bin'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b'\x00\x01' + b'sk-' + b'f' * 24 + b'\x00')
        self.assertIn('assets/token.bin: binary: api-token', sdd.scan(self.root))
        noise = self.root / 'assets' / 'noise.bin'
        noise.write_bytes(b'\x00\x01sk-\x00' + os.urandom(4096))
        self.assertFalse(any('noise.bin' in f for f in sdd.scan(self.root)))

    def test_ordinary_image_only_noted(self):
        png = self.root / 'assets' / 'icon.png'
        png.parent.mkdir(parents=True, exist_ok=True)
        png.write_bytes(b'\x89PNG\r\n\x1a\n' + os.urandom(3000))
        notes = []
        findings = sdd.scan(self.root, notes)
        self.assertEqual(findings, [])
        self.assertTrue(any('assets/icon.png' in note for note in notes), notes)
        r = self.cli('scan')
        self.assertIn('二进制待人工核对', r.stdout)
        self.assertIn('assets/icon.png', r.stdout)


class StagedHook(Workspace):
    def setUp(self):
        super().setUp()
        self.git('init', '-q', '-b', 'main')
        self.git('add', sdd.GATE_FILE)
        self.git('-c', 'user.name=hook', '-c', 'user.email=hook@example.com',
                 'commit', '-qm', 'table')

    def test_token_anywhere_in_staged_tree_is_caught(self):
        for rel in ('crates/ice-app/src/leak.rs', 'docs/notes.md', 'README.md'):
            with self.subTest(rel=rel):
                self.put(rel, f'const K: &str = "{TOKEN}";\n')
                self.git('add', rel)
                findings = staged_findings(self.root)
                self.assertTrue(any(rel in f and 'api-token' in f for f in findings), findings)
                self.assertNotIn(TOKEN, str(findings))
                self.git('reset', '-q', '--', rel)
                (self.root / rel).unlink()

    def test_clean_staging_passes(self):
        self.put('crates/clean.rs', 'fn main() { println!("hi"); }\n')
        self.git('add', 'crates/clean.rs')
        self.assertEqual(staged_findings(self.root), [])

    def test_hook_agrees_with_full_scan(self):
        self.put('crates/both.rs', f'参考 {LATIN}，key = "{TOKEN}"\n')
        self.git('add', 'crates/both.rs')
        staged = set(staged_findings(self.root))
        scanned = {f for f in sdd.scan(self.root) if f.startswith('crates/both.rs')}
        self.assertTrue(staged)
        self.assertEqual(staged, scanned)

    def test_history_reports_word_removed_later(self):
        content = f'{LATIN}\n' + '-----BEGIN OPENSSH ' + 'PRIVATE KEY-----\n'
        self.put('docs/old.md', content)
        self.git('add', 'docs/old.md')
        self.git('commit', '-qm', 'add old note')
        self.put('docs/old.md', 'neutral text\n')
        self.git('add', 'docs/old.md')
        self.git('commit', '-qm', 'neutralize old note')
        self.assertEqual(sdd.scan(self.root), [])
        index, problems = sdd.gate_index(self.root)
        self.assertEqual(problems, [])
        hits = sdd.history_findings(self.root, index)
        matched = [h for h in hits if h.startswith('docs/old.md') and h.endswith(': third-party-brand')]
        self.assertEqual(len(matched), 1, hits)
        self.assertFalse(any('private-key' in h for h in hits), hits)

    def test_history_reports_commit_message(self):
        self.put('docs/note.md', 'clean\n')
        self.git('add', 'docs/note.md')
        self.git('commit', '-qm', f'refer {LATIN} here')
        index, problems = sdd.gate_index(self.root)
        self.assertEqual(problems, [])
        hits = sdd.history_findings(self.root, index)
        self.assertTrue(any(re.fullmatch(r'提交 [0-9a-f]{7}:1: third-party-brand', h) for h in hits), hits)

    def test_history_clean_is_empty(self):
        index, problems = sdd.gate_index(self.root)
        self.assertEqual(problems, [])
        self.assertEqual(sdd.history_findings(self.root, index), [])


if __name__ == '__main__':
    unittest.main()
