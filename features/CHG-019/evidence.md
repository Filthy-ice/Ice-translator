Change: CHG-019
Version: v0.1
Spec-Hash: cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-11-24T06:11:21+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "-p", "ice-app"] exit=0；附件：evidence/0001-V-001.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:11:32+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0002-V-002.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:11:33+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"] exit=0；附件：evidence/0003-V-003.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:11:33+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["cargo", "tree", "-p", "ice-app", "-e", "normal"] exit=0；附件：evidence/0004-V-004.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:11:34+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0005-V-005.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:11:34+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "grep -q 'fn all_at_once' crates/ice-app/src/jobs.rs && grep -q 'fn grab_via_tool' crates/ice-app/src/jobs.rs && grep -q 'NoPermission' crates/ice-app/src/system/capture.rs && grep -q 'fn to_rgba' crates/ice-app/src/system/sck.rs && ! grep -q 'CGDisplayCreateImage' crates/ice-app/src/system/capture.rs && ! grep -q 'CGDisplayCreateImage' crates/ice-app/src/system/sck.rs"] exit=0；附件：evidence/0006-V-006.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:12:08+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "swift tools/check_capture_cost.swift 5"] exit=0；附件：evidence/0007-V-008.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a

- 2026-11-24T06:12:53+00:00 V-007 **observed** BUSINESS_CONFIRMED/business
  实测按下→灰罩 191ms（改前 710ms），用户判'现在可以了，很快'；W-19.1 观感逐点与 W-19.2 权限路径待走查；附件：evidence/0008-V-007.txt；Spec：cf23062b48ff532245ab2a7910a089f873c14f943bbacd029f634ac43063598a
