#!/usr/bin/env python3
"""Scan every staged byte, including secrets removed only from the worktree.

CHG-023：范围与判定全部复用 sdd 模块——暂存区里每一个新增/修改/重命名的文件都过，
不再只挑台账目录；词表摘要化、占位符口径与 ./sdd scan 同一套，防"两条路各写一套数"。
"""
from pathlib import Path
import subprocess
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from sdd import binary_findings, decode_text, gate_index, text_findings


def staged_findings(root):
    names = subprocess.run(['git', '-C', str(root), 'diff', '--cached', '--name-only', '--diff-filter=ACMR', '-z'],
                           capture_output=True, check=True).stdout.split(b'\0')
    index, findings = gate_index(Path(root))
    for name in filter(None, names):
        path = name.decode('utf-8', errors='replace')
        blob = subprocess.run(['git', '-C', str(root), 'show', ':' + path], capture_output=True, check=True).stdout
        content = decode_text(blob)
        findings += (binary_findings(path, blob) if content is None
                     else text_findings(path, content, index))
    return findings


if __name__ == '__main__':
    root = Path(subprocess.run(['git', 'rev-parse', '--show-toplevel'], capture_output=True, text=True, check=True).stdout.strip())
    findings = staged_findings(root)
    if findings:
        print('\n'.join(findings), file=sys.stderr)
        raise SystemExit(2)
    print('暂存文件敏感信息扫描通过（全量暂存文件，与 ./sdd scan 同一判定）')
