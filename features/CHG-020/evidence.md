Change: CHG-020
Version: v0.1
Spec-Hash: c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-11-26T02:38:51+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0001-V-001.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:38:51+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "python3 tools/package_app.py --out /tmp/ice-app-check && codesign --verify /tmp/ice-app-check/IceTranslator.app"] exit=0；附件：evidence/0002-V-002.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:50:05+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0003-V-001.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150

- 2026-11-26T02:50:06+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "python3 tools/package_app.py --out /tmp/ice-app-check && codesign --verify /tmp/ice-app-check/IceTranslator.app"] exit=0；附件：evidence/0004-V-002.txt；Spec：c74791c1967731332caeb4026280117dccdac2f0e06b9e45111a4f366fe49150
