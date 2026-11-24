Change: CHG-017
Version: v0.3
Spec-Hash: 1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-11-24T06:12:18+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "-p", "ice-app"] exit=0；附件：evidence/0001-V-001.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:22+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0002-V-002.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:22+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"] exit=0；附件：evidence/0003-V-003.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:22+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["cargo", "tree", "-p", "ice-app", "-e", "normal"] exit=0；附件：evidence/0004-V-004.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:23+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0005-V-005.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:23+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "grep -q 'fn pill_props' crates/ice-app/src/system/selection.rs && grep -q 'fn style_dropdowns' crates/ice-app/src/system/selection.rs && grep -q 'bar::props_width' crates/ice-app/src/system/selection.rs && grep -q 'fn readout_rect' crates/ice-app/src/system/bar.rs && grep -q 'fn resize_keep_center' crates/ice-app/src/system/selection.rs && ! grep -q 'fn opts_in_bar' crates/ice-app/src/system/selection.rs && ! grep -q 'fn size_label' crates/ice-app/src/system/selection.rs"] exit=0；附件：evidence/0006-V-006.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:25+00:00 V-008 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "-p", "ice-app", "--bin", "ice-translator"] exit=0；附件：evidence/0007-V-008.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6

- 2026-11-24T06:12:53+00:00 V-007 **observed** BUSINESS_CONFIRMED/business
  属性全搬进第二颗、读数条位数、序号改大小已真机复核（'没问题了'）；W-17.5 滚轮方向一格待回；附件：evidence/0008-V-007.txt；Spec：1fbfa63925491f9a61f5a82d6bee49de8a81016a531b61f43e1113ad1bbdc3a6
