#!/usr/bin/env python3
"""第三方许可清单与随包附带的回归。"""
import inspect
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'tools'))
import package_app

NOTICE = ROOT / 'THIRD_PARTY_NOTICES.md'
NOTICE_NAME = 'THIRD_PARTY_NOTICES.md'
# 内置字体随发布二进制分发，负有附字体许可文本的义务；它的许可文件叫 OFL/UFL，不带 license 字样
FONTS = 'epaint_default_fonts'


class NoticeContent(unittest.TestCase):
    def test_check_passes(self):
        r = subprocess.run([sys.executable, '-B', str(ROOT / 'tools' / 'third_party_notices.py'), '--check'],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_rows_and_anchors(self):
        text = NOTICE.read_text(encoding='utf-8')
        rows = [l for l in text.splitlines()
                if l.startswith('| ') and not l.startswith('| 组件') and not l.startswith('|---')]
        self.assertGreater(len(rows), 50)
        anchors = set(re.findall(r'^### (L\d+)$', text, re.M))
        self.assertGreater(len(anchors), 20)
        names = set()
        for row in rows:
            cells = [c.strip() for c in re.split(r'(?<!\\)\|', row)[1:-1]]
            self.assertEqual(len(cells), 5, row)
            name, version, license_id, upstream, full = cells
            names.add(name)
            self.assertRegex(version, r'^\d+\.\d+', name)
            # 没附全文的行必须至少声明了许可标识：两者都没有时生成器就非零退出了
            self.assertTrue(license_id != '（未声明）' or full != '（上游未随源码附许可文件）', name)
            for anchor in re.findall(r'\[(L\d+)\]', full):
                self.assertIn(anchor, anchors, (name, anchor))
        self.assertIn(FONTS, names)
        for anchor in anchors:
            self.assertIn(f'[{anchor}](#{anchor.lower()})', text, anchor)

    def test_font_licence_texts_are_attached(self):
        text = NOTICE.read_text(encoding='utf-8')
        row = next(l for l in text.splitlines() if l.startswith(f'| {FONTS} |'))
        self.assertGreaterEqual(len(re.findall(r'\[L\d+\]', row)), 2, row)
        self.assertRegex(text, r'(?i)sil open font licen[cs]e')
        self.assertRegex(text, r'(?i)ubuntu font licen[cs]e')


class Bundle(unittest.TestCase):
    def test_copy_matches_repo_file(self):
        with tempfile.TemporaryDirectory() as d:
            target = package_app.copy_notices(Path(d) / 'X.app')
            self.assertEqual(target, Path(d) / 'X.app' / 'Contents' / 'Resources' / NOTICE_NAME)
            self.assertEqual(target.read_bytes(), NOTICE.read_bytes())

    def test_missing_notice_exits(self):
        with tempfile.TemporaryDirectory() as d:
            saved = package_app.ROOT
            package_app.ROOT = Path(d)
            try:
                with self.assertRaises(SystemExit):
                    package_app.copy_notices(Path(d) / 'X.app')
            finally:
                package_app.ROOT = saved

    def test_copy_happens_before_signing_and_is_read_back(self):
        source = inspect.getsource(package_app.package)
        self.assertLess(source.index('copy_notices(bundle)'), source.index('"codesign"'))
        self.assertIn('notice.read_bytes()', inspect.getsource(package_app.verify))


if __name__ == '__main__':
    unittest.main()
