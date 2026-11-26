#!/usr/bin/env python3
"""把已编好的 ice-translator 二进制装进最小 .app 外壳并 adhoc 签名。

存在的理由只有一条：裸 Mach-O 没有应用身份，系统按"谁把它启动出来的"记屏幕录制
权限，「录屏与系统录音」里既看不到也关不掉本应用（CHG-020 spec 事实 1/2/3）。
本包只解决身份：不签证书、不公证、不出 dmg、不放图标（`.icns` 由用户 2026-11-25
判"往后面放"，等 Dock 图标留白口径定稿后一起做）。
"""

import argparse
import plistlib
import re
import shutil
import subprocess
import sys
from pathlib import Path

# 全仓唯一出处。改它等于把所有老用户「录屏与系统录音」里那一行作废、要重勾一次，
# 所以 CHG-020 REQ-002 把它钉成常数，改动必须走 revise 重新评审。
BUNDLE_ID = "com.Filthy-ice.IceTranslator"
APP_NAME = "IceTranslator"
EXECUTABLE = "ice-translator"

ROOT = Path(__file__).resolve().parents[1]


def cargo_version() -> str:
    """从根 Cargo.toml 的 [workspace.package] 段取版本。

    必须先切段再找：`[workspace.dependencies]` 里到处是 `version = "…"`，
    全文正则第一个抓到的会是某个依赖的版本，不是应用的。
    """
    text = (ROOT / "Cargo.toml").read_text()
    _, _, tail = text.partition("[workspace.package]")
    match = re.search(r'^version\s*=\s*"([^"]+)"', tail, re.MULTILINE)
    if not match:
        sys.exit("根 Cargo.toml 的 [workspace.package] 段里没有 version")
    return match.group(1)


def build_plist(version: str) -> dict:
    return {
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleName": APP_NAME,
        "CFBundleDisplayName": APP_NAME,
        "CFBundleExecutable": EXECUTABLE,
        "CFBundlePackageType": "APPL",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleShortVersionString": version,
        # 固定 1 是 CHG-020 Q-001 的裁定：本包只管身份，发布节奏挂 P8。
        "CFBundleVersion": "1",
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        # 故意不写 LSMinimumSystemVersion：CHG-019 Q-002 定了"按运行时能力判断、
        # 不把下限写成对外承诺"，在这里写一个数字就是替产品做那个尚未批准的承诺。
    }


def package(binary: Path, out_dir: Path) -> str:
    version = cargo_version()
    bundle = out_dir / f"{APP_NAME}.app"
    if not binary.is_file():
        sys.exit(f"{binary} 不存在——先 `cargo build --release -p ice-app`，或 --bin 指一个已编好的")

    # 先删后建：旧二进制混在新壳里是这类脚本最难查的故障（签名看着对、跑的是上一版）。
    shutil.rmtree(bundle, ignore_errors=True)
    (bundle / "Contents" / "MacOS").mkdir(parents=True)
    shutil.copy2(binary, bundle / "Contents" / "MacOS" / EXECUTABLE)
    with open(bundle / "Contents" / "Info.plist", "wb") as handle:
        plistlib.dump(build_plist(version), handle)

    # 签名必须最后做：签完再动任何文件等于白签。
    subprocess.run(
        ["codesign", "--force", "--sign", "-", "--identifier", BUNDLE_ID, str(bundle)],
        check=True,
        capture_output=True,
    )
    verify(bundle, version)
    return version


def verify(bundle: Path, version: str) -> None:
    """自己回读产物：版本号与身份对不上就当场失败，不留到用户那边才发现。"""
    detail = subprocess.run(["codesign", "-dv", str(bundle)], capture_output=True, text=True)
    identity = dict(
        line.split("=", 1) for line in detail.stderr.splitlines() if "=" in line
    ).get("Identifier")
    if identity != BUNDLE_ID:
        sys.exit(f"签名里的身份是 {identity!r}，不是 {BUNDLE_ID!r}")
    with open(bundle / "Contents" / "Info.plist", "rb") as handle:
        plist = plistlib.load(handle)
    if plist["CFBundleShortVersionString"] != version:
        sys.exit("Info.plist 的版本与 Cargo.toml 对不上")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bin", type=Path, default=ROOT / "target" / "release" / EXECUTABLE)
    parser.add_argument("--out", type=Path, default=ROOT / "dist", help="放壳的目录，壳名固定 IceTranslator.app")
    args = parser.parse_args()

    version = package(args.bin, args.out)
    print(f"{args.out / (APP_NAME + '.app')}  CFBundleShortVersionString={version}  CFBundleVersion=1")
    print("起它：open 它，别放 /tmp（那里 LaunchServices 反查不到地址，权限面板列不出这一行）")
    # 顺序坑（2026-11-26 真机两次踩实）：重签换了 cdhash，旧记录锁的是上一个签名，
    # **先打开开关再清 = 白开**。这里只提示，执行只能用户自己在终端敲。
    print(f"重签过就要先清旧记录再勾：tccutil reset ScreenCapture {BUNDLE_ID}")


if __name__ == "__main__":
    main()
