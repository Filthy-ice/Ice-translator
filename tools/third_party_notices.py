#!/usr/bin/env python3
"""生成／校验 THIRD_PARTY_NOTICES.md：随发布物分发的第三方组件许可清单。

用法：python3 tools/third_party_notices.py           生成并写盘
      python3 tools/third_party_notices.py --check    重生成后与仓内文件逐字节比对
退出码：0 通过；1 清单与锁文件不一致；2 有 crate 既无许可标识又无许可文件。
"""
import difflib
import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'THIRD_PARTY_NOTICES.md'
TARGETS = ('aarch64-apple-darwin', 'x86_64-apple-darwin')
# 许可文件：名字里带这些字样的文件（不分大小写；字体许可的缩写 ofl/ufl 也认），
# crate 根目录与一层子目录各找一遍；名字本身就叫 licenses 一类的子目录整个都算
LICENSE_NAME = re.compile(r'(^|[^a-z])(licen[cs]e|copying|copyright|notice|unlicense|patents|ofl|ufl)([^a-z]|$)', re.I)
LICENSE_DIR = re.compile(r'^(licen[cs]es?|copying|copyright|notice)$', re.I)
CODE_SUFFIX = {'.rs', '.c', '.h', '.cpp', '.py', '.js', '.ts', '.json', '.toml', '.yaml', '.yml', '.lock',
               '.png', '.jpg', '.jpeg', '.gif', '.ttf', '.otf', '.woff', '.woff2'}
CELL_MISSING = '（未声明）'
CELL_NOFILE = '（上游未随源码附许可文件）'


def metadata(target):
    cmd = ['cargo', 'metadata', '--format-version', '1', '--locked', '--offline',
           '--manifest-path', str(ROOT / 'Cargo.toml'), '--filter-platform', target]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit('cargo metadata 失败：' + r.stderr.strip())
    return json.loads(r.stdout)


def release_crates():
    """发布构建会编译到的第三方 crate：两个 macOS 目标取并集，自工作区成员沿非 dev 边可达。

    拿不到 resolve 图时退化为"锁文件里所有非成员包"——清单宁多勿漏。
    """
    packages, edges = {}, {}
    for target in TARGETS:
        doc = metadata(target)
        for p in doc['packages']:
            packages[p['id']] = p
        for node in (doc.get('resolve') or {}).get('nodes', []):
            dep = edges.setdefault(node['id'], set())
            for d in node['deps']:
                kinds = d.get('dep_kinds') or [{}]
                if any(k.get('kind') in (None, 'build') for k in kinds):
                    dep.add(d['pkg'])
    members = {i for i, p in packages.items() if not p.get('source')}
    by_name = lambda p: (p['name'].lower(), p['version'])   # noqa: E731
    if not edges:
        return sorted((p for i, p in packages.items() if i not in members), key=by_name)
    seen, todo = set(), list(members)
    while todo:
        for d in edges.get(todo.pop(), ()):
            if d not in seen:
                seen.add(d)
                todo.append(d)
    return sorted((packages[i] for i in seen if i in packages and i not in members), key=by_name)


def license_texts(p):
    base = Path(p['manifest_path']).parent
    files = [base / p['license_file']] if p.get('license_file') else []
    if base.is_dir():
        for d in (base, *sorted(x for x in base.iterdir() if x.is_dir())):
            if d != base and LICENSE_DIR.match(d.name):
                files += sorted(x for x in d.iterdir() if x.is_file() and x.stat().st_size <= 1 << 20)
                continue
            files += sorted(x for x in d.iterdir()
                            if x.is_file() and x.suffix.lower() not in CODE_SUFFIX
                            and LICENSE_NAME.search(x.name) and x.stat().st_size <= 1 << 20)
    out = []
    for f in files:
        if not f.is_file():
            continue
        data = f.read_bytes()
        if not data.strip():
            continue
        try:
            out.append(data.decode('utf-8'))
        except UnicodeDecodeError:
            out.append(data.decode('latin-1'))   # 单字节到码点一一对应，转码无损
    return out


def identifiers(expression):
    return {t for t in re.split(r'[\s(),]+', expression or '') if t and t not in ('OR', 'AND', 'WITH')}


def fence(text):
    return '`' * max(4, max((len(r) for r in re.findall(r'`+', text)), default=0) + 1)


def cell(value):
    return str(value).replace('|', '\\|').replace('\n', ' ')


def generate():
    crates = release_crates()
    texts, order = {}, []          # 归一化摘要 -> 编号；order 记首次出现的全文
    rows, missing = [], []
    with_text, without_text = set(), set()
    for p in crates:
        links = []
        for t in license_texts(p):
            key = hashlib.sha256(re.sub(r'\s+', ' ', t).strip().encode()).hexdigest()
            if key not in texts:
                texts[key] = len(texts) + 1
                order.append(t)
            links.append(texts[key])
        lic = (p.get('license') or '').strip()
        (with_text if links else without_text).update(identifiers(lic))
        if not lic and not links:
            missing.append(f"{p['name']} {p['version']}")
        rows.append('| %s | %s | %s | %s | %s |' % (
            cell(p['name']), cell(p['version']), cell(lic) or CELL_MISSING,
            ('<' + cell(p['repository']) + '>') if p.get('repository') else '—',
            '、'.join(f'[L{n}](#l{n})' for n in sorted(set(links))) or CELL_NOFILE))
    gap = sorted(without_text - with_text)
    head = [
        '# 第三方组件许可清单', '',
        '> 本文件由 `tools/third_party_notices.py` 按 `Cargo.lock` 生成，**请勿手改**；依赖变化后运行 `python3 tools/third_party_notices.py` 重新生成，`python3 tools/third_party_notices.py --check` 用来核对。',
        f'> 范围：macOS（arm64、x86_64）发布构建会编译到的第三方 crate（自工作区成员沿非 dev 依赖边可达，含构建期依赖，不含仅测试用的依赖），共 {len(crates)} 个；许可全文 {len(order)} 份。',
        '> 本项目自身代码的许可见仓库根目录 `LICENSE`；下列组件各自沿用其上游许可，全文逐字取自各 crate 源码包自带的许可文件。',
        '> 标"（上游未随源码附许可文件）"的组件，其源码包里上游没有放许可文件，这里只列上游声明的许可标识。',
    ]
    if gap:
        head.append('> 以下许可标识只有声明、表中没有任何组件附其全文，需另行向上游仓库取全文补上：' + '、'.join(gap))
    head += ['', '| 组件 | 版本 | 许可标识 | 上游 | 许可全文 |', '|---|---|---|---|---|']
    body = ['', '## 许可全文', '']
    for n, t in sorted(zip(texts.values(), order)):
        body += [f'### L{n}', '', fence(t) + 'text', t.rstrip('\n'), fence(t), '']
    return '\n'.join(head + rows + body), len(crates), len(order), missing, gap


def main():
    check = sys.argv[1:] == ['--check']
    text, n, m, missing, gap = generate()
    data = text.encode('utf-8')
    if check:
        if not OUT.is_file():
            sys.exit(f'{OUT.name} 不存在，先运行 python3 tools/third_party_notices.py')
        current = OUT.read_bytes()
        if current != data:
            hunks = [l for l in difflib.unified_diff(current.decode('utf-8').splitlines(), text.splitlines(),
                                                    lineterm='', n=0) if l.startswith('@@')]
            print(f'{OUT.name} 与按 Cargo.lock 重生成的结果不一致（{len(hunks)} 处，第一处 {hunks[0] if hunks else "?"}）'
                  '——运行 python3 tools/third_party_notices.py 重新生成')
            sys.exit(1)
        print(f'第三方许可清单与锁文件一致：{n} 个 crate，{m} 份许可全文')
    else:
        OUT.write_bytes(data)
        print(f'已生成 {OUT.name}：第三方 crate {n} 个（含构建期依赖）；许可全文 {m} 份')
    if gap:
        print('只有声明、没有任何组件附全文的许可标识：' + '、'.join(gap))
    if missing:
        print('既无许可标识又无许可文件的 crate：')
        for name in missing:
            print('   ', name)
        sys.exit(2)


if __name__ == '__main__':
    main()
