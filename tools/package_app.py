#!/usr/bin/env python3
"""把已编好的 ice-translator 二进制装进最小 .app 外壳并签名。

存在的理由只有一条：裸 Mach-O 没有应用身份，系统按"谁把它启动出来的"记屏幕录制
权限，「录屏与系统录音」里既看不到也关不掉本应用（CHG-020 spec 事实 1/2/3）。
本包只管身份：不出 dmg、不公证、不放图标（`.icns` 由用户 2026-11-25 判"往后面放"，
等 Dock 图标留白口径定稿后一起做）。签名优先用本机自签身份（`setup_local_signing.sh`
建的），没有那张证书才退回 adhoc。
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
# 和 tools/setup_local_signing.sh 里的 CERT_NAME 是同一个字符串的两处写法，改一边要改两边。
SIGN_IDENTITY = "IceTranslator Local Code Signing"
NOTICE_FILE = "THIRD_PARTY_NOTICES.md"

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


def signing_identity() -> str:
    """有本机自签身份就用它，没有才退回 adhoc（"-"）。

    两者的区别不是"签没签"，而是系统拿什么认这个应用：证书签名锚的是证书，
    adhoc 锚的是 cdhash——后者每重编一次就变，用户已经勾上的屏幕录制当场作废。
    """
    out = subprocess.run(
        ["security", "find-identity", "-v", "-p", "codesigning"],
        capture_output=True,
        text=True,
    )
    return SIGN_IDENTITY if f'"{SIGN_IDENTITY}"' in out.stdout else "-"


def designated_requirement(bundle: Path) -> str:
    """回读系统将来匹配授权用的那条要求——授权能不能跨重编存活，只看这一行。

    `-r-` 把要求打在 stdout，`-d` 那些打在 stderr，两边都扫一遍才不依赖这个分工。
    """
    out = subprocess.run(["codesign", "-d", "-r-", str(bundle)], capture_output=True, text=True)
    for line in (out.stdout + out.stderr).splitlines():
        if line.startswith("designated =>"):
            return line
    sys.exit(f"读不到 designated requirement：{(out.stdout + out.stderr).strip()}")


def copy_notices(bundle: Path) -> Path:
    """把第三方许可清单装进壳里。必须在签名之前调用——签完再放文件等于白签。"""
    source = ROOT / NOTICE_FILE
    if not source.is_file():
        sys.exit(f"{source} 不存在——先 python3 tools/third_party_notices.py 生成")
    target = bundle / "Contents" / "Resources" / NOTICE_FILE
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(source, target)
    return target


def package(binary: Path, out_dir: Path) -> tuple[str, str]:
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

    notice = copy_notices(bundle)
    identity = signing_identity()
    cmd = ["codesign", "--force", "--sign", identity, "--identifier", BUNDLE_ID]
    if identity != "-":
        # 自签身份到苹果时间戳服务没有信任链，且这一步不该依赖网络。
        cmd.append("--timestamp=none")
    cmd.append(str(bundle))
    # 签名必须最后做：签完再动任何文件等于白签。
    signed = subprocess.run(cmd, capture_output=True, text=True)
    if signed.returncode != 0:
        # codesign 把原因只写在 stderr。用 check=True 的话异常里只剩一句 exit status 1，
        # 而"这二进制签不了"恰恰是要当场看到的那一行。
        sys.exit(f"codesign 失败（退出码 {signed.returncode}）："
                 f"{(signed.stdout + signed.stderr).strip()}")
    verify(bundle, version, identity, notice)
    return version, identity


def verify(bundle: Path, version: str, identity: str, notice: Path) -> None:
    """自己回读产物：版本号与身份对不上就当场失败，不留到用户那边才发现。"""
    detail = subprocess.run(["codesign", "-dv", str(bundle)], capture_output=True, text=True)
    signed_as = dict(
        line.split("=", 1) for line in detail.stderr.splitlines() if "=" in line
    ).get("Identifier")
    if signed_as != BUNDLE_ID:
        sys.exit(f"签名里的身份是 {signed_as!r}，不是 {BUNDLE_ID!r}")
    with open(bundle / "Contents" / "Info.plist", "rb") as handle:
        plist = plistlib.load(handle)
    if plist["CFBundleShortVersionString"] != version:
        sys.exit("Info.plist 的版本与 Cargo.toml 对不上")
    if notice.read_bytes() != (ROOT / NOTICE_FILE).read_bytes():
        sys.exit("壳里的第三方许可清单与仓内不一致")
    requirement = designated_requirement(bundle)
    if identity != "-" and "certificate leaf" not in requirement:
        sys.exit(
            f"要拿证书签，读回来的却是 {requirement}——锚回 cdhash 就等于下次重打包作废用户一次授权"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bin", type=Path, default=ROOT / "target" / "release" / EXECUTABLE)
    parser.add_argument("--out", type=Path, default=ROOT / "dist", help="放壳的目录，壳名固定 IceTranslator.app")
    args = parser.parse_args()

    bundle = args.out / (APP_NAME + ".app")
    version, identity = package(args.bin, args.out)
    print(f"{bundle}  CFBundleShortVersionString={version}  CFBundleVersion=1")
    print(f"随包附带：{bundle}/Contents/Resources/{NOTICE_FILE}")
    print(f"签名身份：{identity if identity != '-' else 'adhoc（没有可锚的证书）'}")
    print(f"系统认的那条要求：{designated_requirement(bundle)}")
    print("起它：open 它，别放 /tmp（那里 LaunchServices 反查不到地址，权限面板列不出这一行）")
    # 顺序坑（2026-11-26 真机两次踩实）：adhoc 重签换了 cdhash，旧记录锁的是上一个签名，
    # **先打开开关再清 = 白开**。这里只提示，执行只能用户自己在终端敲。
    if identity == "-":
        print("adhoc 每重打包一次就作废一次授权；建个本机身份免得反复勾：bash tools/setup_local_signing.sh")
        print(f"重签过就要先清旧记录再勾：tccutil reset ScreenCapture {BUNDLE_ID}")
    else:
        print("证书签名：以后重打包不再作废授权，勾一次长期留着。")
        print(f"只有第一次从 adhoc 换成证书那回要清旧记录（只能你自己敲）：tccutil reset ScreenCapture {BUNDLE_ID}")


if __name__ == "__main__":
    main()
