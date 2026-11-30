Change: CHG-020
Version: v0.2
Spec-Hash: ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-11-26T02:38:51+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0001-V-001.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:38:51+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "python3 tools/package_app.py --out /tmp/ice-app-check && codesign --verify /tmp/ice-app-check/IceTranslator.app"] exit=0；附件：evidence/0002-V-002.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:50:05+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0003-V-001.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:50:06+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "python3 tools/package_app.py --out /tmp/ice-app-check && codesign --verify /tmp/ice-app-check/IceTranslator.app"] exit=0；附件：evidence/0004-V-002.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-30T02:30:40+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0005-V-001.txt；Spec：ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

- 2026-11-30T02:30:41+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "python3 tools/package_app.py --out /tmp/ice-app-check && codesign --verify /tmp/ice-app-check/IceTranslator.app"] exit=0；附件：evidence/0006-V-002.txt；Spec：ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

- 2026-11-30T02:30:41+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "set -e\nID=\"IceTranslator Local Code Signing\"\nsecurity find-identity -v -p codesigning | grep -q \"$ID\" || { echo \"本机没有那张自签身份，先跑 bash tools/setup_local_signing.sh\"; exit 1; }\nfor t in ls pwd; do\n  rm -rf /tmp/ice-dr-$t\n  mkdir -p /tmp/ice-dr-$t/probe.app/Contents/MacOS\n  cp /bin/$t /tmp/ice-dr-$t/probe.app/Contents/MacOS/probe\n  codesign --force --sign \"$ID\" --identifier com.Filthy-ice.DrProbe --timestamp=none /tmp/ice-dr-$t/probe.app/Contents/MacOS/probe\ndone\nA=$(codesign -d -r- /tmp/ice-dr-ls/probe.app/Contents/MacOS/probe 2>&1 | grep '^designated =>')\nB=$(codesign -d -r- /tmp/ice-dr-pwd/probe.app/Contents/MacOS/probe 2>&1 | grep '^designated =>')\necho \"A: $A\"\necho \"B: $B\"\necho \"$A\" | grep -q \"certificate leaf\" || { echo \"要求没锚在证书上，锚的是这份二进制本身，重打包就作废授权\"; exit 1; }\n[ \"$A\" = \"$B\" ] || { echo \"两个内容不同的二进制签出来的要求不一致，A 方案没治到本\"; exit 1; }\necho \"两个不同二进制的设计要求一致且锚在证书上：重打包不作废已勾授权\""] exit=0；附件：evidence/0007-V-004.txt；Spec：ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

- 2026-11-30T02:32:28+00:00 V-005 **passed** BUSINESS_CONFIRMED/business
  W-20.4/W-20.5 实测过：2026-11-27 用户清完旧记录重勾后 screens=2，换内容不同的二进制重打包不清不重勾仍 screens=2；2026-11-30 隔三天各复核一次，两发读数仍是 screens=2（壳内文件 sha256 从 fe3a7711… 换到 33850fbc…，签名身份与 DR 未变）。授权跟着证书走，不跟二进制内容走；附件：evidence/0008-V-005.txt；Spec：ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c

- 2026-11-30T02:32:28+00:00 V-003 **observed** BUSINESS_CONFIRMED/business
  三格里 W-20.1/W-20.2 有结论，W-20.3 那串逐项（标注八工具/贴图/托盘/设置读写）与 D-49 复测未回，所以整条记 observed，不冒充 passed；附件：evidence/0009-V-003.txt；Spec：ab7af937d0bf205fc0634e58cd21a83f7bb21093d42226275e76db0ec469fa1c
