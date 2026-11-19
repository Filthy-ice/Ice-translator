Change: CHG-018
Version: v0.1
Spec-Hash: f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

# Evidence（由 evidence.json 生成，勿直接修改）

- 2026-11-19T08:16:47+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "-p", "ice-app"] exit=0；附件：evidence/0001-V-001.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:16:51+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0002-V-002.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:16:56+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"] exit=0；附件：evidence/0003-V-003.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:16:56+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["cargo", "tree", "-p", "ice-app", "-e", "normal"] exit=0；附件：evidence/0004-V-004.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:16:57+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0005-V-005.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:16:57+00:00 V-006 **failed** VERIFIED_CODE/local
  argv=["bash", "-c", "grep -c 'singleline' crates/ice-app/src/system/selection.rs; grep -c \"split('\\\\\\\\n')\" crates/ice-app/src/system/annotate.rs; grep -c 'fn text_layout' crates/ice-app/src/system/annotate.rs"] exit=1；附件：evidence/0006-V-006.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:19:57+00:00 V-001 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "-p", "ice-app"] exit=0；附件：evidence/0007-V-001.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:20:02+00:00 V-002 **passed** VERIFIED_CODE/local
  argv=["cargo", "test", "--workspace"] exit=0；附件：evidence/0008-V-002.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:20:03+00:00 V-003 **passed** VERIFIED_CODE/local
  argv=["cargo", "clippy", "--workspace", "--all-targets", "--", "-D", "warnings"] exit=0；附件：evidence/0009-V-003.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:20:04+00:00 V-004 **passed** VERIFIED_CODE/local
  argv=["cargo", "tree", "-p", "ice-app", "-e", "normal"] exit=0；附件：evidence/0010-V-004.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:20:05+00:00 V-005 **passed** VERIFIED_CODE/local
  argv=["./sdd", "scan"] exit=0；附件：evidence/0011-V-005.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df

- 2026-11-19T08:20:05+00:00 V-006 **passed** VERIFIED_CODE/local
  argv=["bash", "-c", "grep -c 'singleline' crates/ice-app/src/system/selection.rs; grep -c \"split('\\\\\\\\n')\" crates/ice-app/src/system/annotate.rs; grep -c 'fn text_layout' crates/ice-app/src/system/annotate.rs"] exit=0；附件：evidence/0012-V-006.txt；Spec：f063c9548f0b86051fdcec6b72c353690b00ae8f9e3a33d33c8a7315dd55c8df
