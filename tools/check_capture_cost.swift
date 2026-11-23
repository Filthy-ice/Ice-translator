#!/usr/bin/env swift
//
// 抓屏三条路的机器判据（CHG-019 开包前的取证，2026-11-23）。
//
// 为什么要这么一条脚本：本包要判的是"把抓屏从子进程换成进程内值不值"，
// 这句话只能拿同一台机器、同一块屏、同一轮里的实测数字来说。
// 待办里那个"45.9ms"是上一次随手跑的，既没留脚本也没分阶段——
// 按仓库的规矩（外部行为不许当事实写进规格，除非能引到取证出处），这里重测一遍。
//
// 三条路分开计时，因为"慢在哪一段"决定换法值不值：
//   A 现路：`/usr/sbin/screencapture -x -o -t png <file>` 子进程 → 读盘 → PNG 解码
//   B 进程内 CGDisplayCreateImage（macOS 14 起标 deprecated，还能不能用要实测）
//   C 进程内 SCScreenshotManager（macOS 14+ 的一次性截图 API，不用起流）
//
// 权限那一格单独报：`CGPreflightScreenCaptureAccess` 只问不给、不弹框。
// 换进程内之后 TCC 归到**调用方自己**头上，这条必须写进规格，不许含糊。
//
// 用法：
//   swift tools/check_capture_cost.swift          # 主屏，10 轮
//   swift tools/check_capture_cost.swift 20       # 改轮数

import Foundation
import CoreGraphics
import ScreenCaptureKit

let rounds = CommandLine.arguments.count > 1 ? (Int(CommandLine.arguments[1]) ?? 10) : 10

func median(_ xs: [Double]) -> Double {
    let s = xs.sorted()
    guard !s.isEmpty else { return .nan }
    let m = s.count / 2
    return s.count % 2 == 1 ? s[m] : (s[m - 1] + s[m]) / 2.0
}

func ms(_ body: () -> Void) -> Double {
    let t = CFAbsoluteTimeGetCurrent()
    body()
    return (CFAbsoluteTimeGetCurrent() - t) * 1000.0
}

let main = CGMainDisplayID()
let ptsW = CGDisplayPixelsWide(main), ptsH = CGDisplayPixelsHigh(main)
print("macOS \(ProcessInfo.processInfo.operatingSystemVersionString)｜主屏 displayID=\(main) 点=\(ptsW)x\(ptsH)")
print("进程内抓屏权限预检 CGPreflightScreenCaptureAccess = \(CGPreflightScreenCaptureAccess())")

// ── A：现路（子进程 + 落盘 + 解码）─────────────────────────────────────────
let dir = URL(fileURLWithPath: NSTemporaryDirectory())
    .appendingPathComponent("cap-cost-\(getpid())")
try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
var spawn: [Double] = [], decode: [Double] = [], total: [Double] = []
var pngBytes = 0
for i in 0..<rounds {
    let out = dir.appendingPathComponent("a-\(i).png")
    let whole = ms {
        spawn.append(ms {
            let p = Process()
            p.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
            p.arguments = ["-x", "-o", "-t", "png", "-D", "1", out.path]
            try? p.run()
            p.waitUntilExit()
        })
        var data: Data?
        decode.append(ms {
            data = try? Data(contentsOf: out)
            if let d = data, let src = CGImageSourceCreateWithData(d as CFData, nil) {
                _ = CGImageSourceCreateImageAtIndex(src, 0, nil)
            }
        })
        pngBytes = data?.count ?? 0
        try? FileManager.default.removeItem(at: out)
    }
    total.append(whole)
}
print(String(format: "A 现路：子进程中位 %.1f ms ＋ 读盘/解码中位 %.1f ms ⇒ 整段中位 %.1f ms（PNG 约 %d KB）",
             median(spawn), median(decode), median(total), pngBytes / 1024))

// ── B：进程内 CGDisplayCreateImage——**这条路在新 SDK 上编译不过** ──────────
// 取证：`CGDirectDisplay.h:383` 标了 `SCREEN_CAPTURE_OBSOLETE(10.6, 14.4, 15.0)`，
// 也就是 deprecated 14.4、**obsoleted 15.0**，Swift 侧直接报 "unavailable in macOS"。
// 这里只查运行期符号还在不在（决定"手写 FFI 硬调"算不算一条退路），不做调用：
// 一个被 SDK 判死的 API 不该进产品路径。
let cgSym = dlsym(dlopen(nil, RTLD_NOW), "CGDisplayCreateImage")
print("B 进程内 CGDisplayCreateImage：SDK 已 obsoleted（macOS 15.0）；运行期符号 \(cgSym == nil ? "不在" : "还在")——\(cgSym == nil ? "连硬调都没退路" : "但被 SDK 判死，不许进产品路径")")

// ── C：进程内 SCScreenshotManager ─────────────────────────────────────────
let sem = DispatchSemaphore(value: 0)
Task {
    var c: [Double] = []
    var cPx = 0
    let content = try? await SCShareableContent.current
    guard let display = content?.displays.first(where: { $0.displayID == main }) else {
        print("C 拿不到 SCDisplay（多半是没给屏幕录制权限）"); sem.signal(); return
    }
    let cfg = SCStreamConfiguration()
    cfg.width = display.width          // 直接按系统给的光栅尺寸问，不自己乘缩放
    cfg.height = display.height
    cfg.showsCursor = false
    let filter = SCContentFilter(display: display, excludingWindows: [])
    for _ in 0..<rounds {
        let inner = DispatchSemaphore(value: 0)
        c.append(ms {
            Task {
                do {
                    let img = try await SCScreenshotManager.captureImage(
                        contentFilter: filter, configuration: cfg)
                    cPx = img.width
                } catch {
                    print("C 失败：\(error)")
                }
                inner.signal()
            }
            inner.wait()
        })
    }
    print(String(format: "C 进程内 SCScreenshotManager：中位 %.1f ms（光栅宽 %dpx）",
                 median(c), cPx))
    sem.signal()
}
sem.wait()
try? FileManager.default.removeItem(at: dir)
