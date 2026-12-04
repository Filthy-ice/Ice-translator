//! 把一扇窗盖到整块屏上（CHG-010 REQ-101 的那一次原生抬层，**全仓唯一出处**）。
//!
//! 为什么要有这个模块，是一条量出来的事实（spec.md 事实 8）：egui 的置顶档是窗口层级 3，
//! 而这台机器上 **Dock 是 20、菜单栏是 24**。于是一扇"置顶"的无边框窗在屏幕下缘会被 Dock
//! 压住一截、在上缘被菜单栏压住一截——对贴图那叫"看起来没置顶"（缺陷 D-30），对截图遮罩
//! 那更严重：遮罩盖不住那两条，"整屏定格、桌面不可操作"这句话就是假的。
//!
//! ## 三条从读数里出来的写法，都不显然
//!
//! 1. **每帧幂等重下，不缓存"我已经抬过了"**。实测：一次 `setLevel:` + `setFrame:` 之后，
//!    AppKit 那侧立刻是新值，而窗口服务器那侧要到**下一轮 runloop**（约 0.01~0.02 秒）才跟上，
//!    而在真实应用里还多一个变量——框架每帧会按它自己的 viewport 设置重新摆一次窗。
//!    这与本仓既有的两条同族（缺陷 D-26 标题栏底色、D-27 Dock 图标："只在启动时下发一次的
//!    原生命令会回到默认"）。所以这里只提供"看一眼、不对就下"的函数，**不返回"已处理过"这种状态**。
//! 2. **抬完必须读回来**，而且读的是**实际给的那一块**，不是我请求的那一块：AppKit 会把没抬层的
//!    窗夹进 `visibleFrame`（实测 `0,63,1920x953`），拿请求值去换算就是"裁出来的图整体偏 63 像素"
//!    那一类查不出根的缺陷（CHG-009 事实 22 同一形状）。读回来的那块交给调用方当**唯一**坐标基准。
//! 3. **不拿 `Fullscreen(true)` 顶替**：那是切一个 Space、带切换动画，为截图这一件事动系统级状态
//!    （REQ-101 明令）。egui 0.37 的 `WindowLevel` 只有三档、`ViewportCommand` 里没有"焦点/更高层级"，
//!    所以这一跳只能落在原生，这里就是它落的地方。
//!
//! ## 服务器侧读数为什么没进实现
//!
//! 理想做法是每帧比对窗口服务器的读数（`CGWindowListCopyWindowInfo`）直到两边一致。那要多开一个
//! crate feature（`objc2-core-graphics/CGWindow`——包体已在依赖图里，但会**改动 `cargo tree` 基线**，
//! 而 V-006 那条依赖零增量的判据正是拿它逐行比对的）。这一版先按"每帧幂等重下 + AppKit 回读"实现，
//! 把"抬了仍然露出 Dock"这一格明确交给走查 **W-6.1**：他真的看见 Dock 压在遮罩上，再回来开那个
//! feature 并同步改 V-006 的基线——**不假装这一半已经验过**。

#[cfg(target_os = "macos")]
use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSApplicationPresentationOptions, NSWindow};
#[cfg(target_os = "macos")]
use std::sync::atomic::AtomicBool;

/// 一次"盖住整块屏"的请求结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cover {
    /// 窗此刻实际的矩形（**全局点坐标**，AppKit 那侧读回来的）
    pub frame: egui::Rect,
    /// 这一刻是不是已经盖住了（frame 与请求的那块一致即算，层级由系统给）
    pub covers: bool,
}

/// 把标题为 `title` 的那扇窗抬到 Dock 与菜单栏之上，并对齐 `target` 那块屏。
///
/// 幂等：已经对了就只读不回写。**每帧都可以调**。拿不到（非 mac、不在主线程、还没建出那扇窗）
/// 一律 `covers = false`，调用方按"这一档只盖住了可用区"处理并**在界面上说一句**
/// （REQ-101：不许静默当成功）。
#[cfg(target_os = "macos")]
pub fn cover_display(title: &str, target: egui::Rect) -> Cover {
    let Some(mtm) = MainThreadMarker::new() else {
        return Cover {
            frame: target,
            covers: false,
        };
    };
    let Some(window) = find_by_title(&mtm, title) else {
        return Cover {
            frame: target,
            covers: false,
        };
    };
    let want = rect_of(target);
    let now = window.frame();
    let level = cover_level();
    if now != want || window.level() != level {
        // 顺序有意义：先抬层再改框。反过来时 AppKit 会按"普通窗"把新框夹回 visibleFrame，
        // 实测那种做法留下的就是 `0,31,1920x1080` 这种"高对上了、上缘还差一条"的半吊子形状。
        window.setLevel(level);
        window.setFrame_display(want, false);
        window.setLevel(level);
    }
    let after = window.frame();
    Cover {
        frame: egui::Rect::from_min_max(
            egui::pos2(after.origin.x as f32, after.origin.y as f32),
            egui::pos2(
                (after.origin.x + after.size.width) as f32,
                (after.origin.y + after.size.height) as f32,
            ),
        ),
        covers: after == want,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn cover_display(_title: &str, target: egui::Rect) -> Cover {
    // 非 mac 拿不到这一跳。整个截图入口在那一侧本来就是 `Unsupported`（`capability()` 那一处），
    // 这里返回 false 只是保证"任何平台都不许把没做到的说成做到了"。
    Cover {
        frame: target,
        covers: false,
    }
}

/// 把应用提到前台，并把那扇 `title` 窗设为键盘窗——**esc 能不能进来就取决于这一句**
/// （spec.md 事实 9 与 16：不激活时注入的 esc 一个事件都进不来）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focus {
    pub active: bool,
    pub key: bool,
}

/// 激活是异步的：实测发出去那一刻读到的是 `active=false`，约 0.1 秒后才翻成 true。
/// 所以这个函数**每帧调不贵**，而调用方 SHALL 拿返回值核对，SHALL NOT "发一次就当成功"
/// （REQ-102；与本仓"回调改了状态要自己叫一次循环"那条纪律同族——动作发了不等于状态变了）。
#[cfg(target_os = "macos")]
pub fn focus(title: &str, escalate: bool) -> Focus {
    use objc2_app_kit::NSApplicationActivationPolicy;
    let Some(mtm) = MainThreadMarker::new() else {
        return Focus {
            active: false,
            key: false,
        };
    };
    let app = NSApplication::sharedApplication(mtm);
    // 激活策略**不再无条件切 Regular**。用户 2026-11-19 报：关窗在托盘存活时截图，
    // 程序坞冒出一枚点不开、图标还是系统占位图的磁贴——根因就是这一切。
    // 同类工具的公开声明是"代理应用"（包里 `LSUIElement=1`），它全程没有 Dock 磁贴，
    // 遮罩照样拿得到键盘；我们运行时切 `.accessory` 是等价状态，所以先按"不碰策略"试。
    // `escalate=true` 是安全网：帧循环试了几帧仍拿不到 key window 才允许切
    // （esc / command+c 收不到比一枚磁贴严重得多，那是 CHG-009 Q-006 已批的行为）。
    if escalate && app.activationPolicy() != NSApplicationActivationPolicy::Regular {
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        // 切成的这一刻给磁贴刷我们自己的图标：裸二进制跑起来没有 bundle 图标，
        // 不刷就是系统那个绿字 `exec` 占位图（D-27 同族，那条只挂在托盘唤回路上）。
        if crate::system::dock::apply() {
            tracing::info!("遮罩：升级切 Regular，已给 Dock 磁贴刷上应用自己的图标");
        } else {
            tracing::warn!("遮罩：升级切 Regular，但磁贴图标没刷上（Dock 会显示系统占位图）");
        }
    }
    app.activate();
    let key = find_by_title(&mtm, title).is_some_and(|w| {
        if !w.isKeyWindow() {
            w.makeKeyAndOrderFront(None);
        }
        w.isKeyWindow()
    });
    Focus {
        active: app.isActive(),
        key,
    }
}

#[cfg(not(target_os = "macos"))]
pub fn focus(_title: &str, _escalate: bool) -> Focus {
    Focus {
        active: false,
        key: false,
    }
}

/// 收尾那一下：把应用藏起来，让键盘焦点回到他刚才那个应用。
///
/// **这一格是诚实的未完成**：`hide` 之后焦点到底回不回得去，我在这台机器上没量成
/// （临时探针自己根本没能把自己激活，那次的 `key=false` 不算数据）。所以这里只提供动作，
/// 不承诺"一定还得回去"；量出来是什么就写进什么，写在 W-6.6。
#[cfg(target_os = "macos")]
pub fn step_back() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    NSApplication::sharedApplication(mtm).hide(None);
}

#[cfg(not(target_os = "macos"))]
pub fn step_back() {}

#[cfg(target_os = "macos")]
fn find_by_title(
    mtm: &objc2::MainThreadMarker,
    title: &str,
) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;
    let app = NSApplication::sharedApplication(*mtm);
    let want = NSString::from_str(title);
    // 同名窗取**最后一个**：AppKit 的列表从前往后排，遮罩是我们刚开的那一扇。
    let mut found: Option<Retained<NSWindow>> = None;
    for window in app.windows().iter() {
        if window.title() == want {
            found = Some(window.clone());
        }
    }
    found
}

#[cfg(target_os = "macos")]
fn rect_of(r: egui::Rect) -> objc2_foundation::NSRect {
    // AppKit 的窗口坐标是**左下原点**、全局点坐标（`CGWindowList` 与 egui 是左上原点）。
    // 这里不做任何翻转：传进来的 `target` 已经是"那扇窗该在的 AppKit 矩形"
    // （由 `screen::displays()` 按 AppKit 口径给出）。翻两次就是遮罩跑到别块屏上那种缺陷。
    objc2_foundation::NSRect {
        origin: objc2_foundation::NSPoint {
            x: r.min.x as f64,
            y: r.min.y as f64,
        },
        size: objc2_foundation::NSSize {
            width: r.width() as f64,
            height: r.height() as f64,
        },
    }
}

/// 遮罩该待的窗口层级。**`NSWindowLevel` 在 objc2 里就是 `isize` 的别名**，所以这里直接给数。
///
/// 25 = 菜单栏那一档(24) + 1：实测这一档同时盖得住 Dock(20) 与菜单栏(24)（`layer=25`）。
/// 不用 screenSaver(1000)：那是给屏保的，会把系统自己的浮层一起压下去。
#[cfg(target_os = "macos")]
const fn cover_level() -> objc2_app_kit::NSWindowLevel {
    25
}

/// chrome（菜单栏那一带）该做什么：截图中就禁用一次，截图结束恢复一次，其余帧不动。
/// 纯函数，无头可测。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeAction {
    /// 不动（绝大多数帧落在这里）。
    Keep,
    /// 进截图期且还没禁成：下发一次"整条收走"。
    Suppress,
    /// 截图期结束且禁用还挂着：还回默认。
    Restore,
}

/// 判定只看三件事实：现在在不在截图期、上一轮禁用成了没有、系统拒过没有。
/// D-53 那版就是在这里栽的：它存了个"要隐藏"的开关当状态，恢复端每帧无条件消费，
/// 抑制只活一帧。判定必须跟着"截图期"这个事实走，不跟着一帧就被冲掉的旗子走。
pub fn chrome_action(capturing: bool, active: bool, failed: bool) -> ChromeAction {
    if capturing && !active && !failed {
        ChromeAction::Suppress
    } else if !capturing && active {
        ChromeAction::Restore
    } else {
        ChromeAction::Keep
    }
}

/// 禁用已经落地（`setPresentationOptions` 成功过一次）。
#[cfg(target_os = "macos")]
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// 系统拒绝过一次：本进程不再试，避免每帧刷同一条拒绝日志（`Restore` 不看它）。
#[cfg(target_os = "macos")]
static FAILED: AtomicBool = AtomicBool::new(false);

/// 遮罩窗此刻的原生读数（D-54 取证用）：层级、框、是不是键盘窗、应用在不在前台，
/// 以及系统此刻**实际生效**的表现选项。`presentationOptions()` 回读的只是"我们存着的"，
/// 没激活的应用存着也不生效；系统认不认要看 `currentSystemPresentationOptions()`。
#[cfg(target_os = "macos")]
pub fn window_state(title: &str) -> Option<String> {
    let mtm = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
    let window = find_by_title(&mtm, title)?;
    let f = window.frame();
    Some(format!(
        "level={} frame={:.0},{:.0} {}x{} key={} active={} effective={:?}",
        window.level(),
        f.origin.x,
        f.origin.y,
        f.size.width,
        f.size.height,
        window.isKeyWindow(),
        app.isActive(),
        app.currentSystemPresentationOptions()
    ))
}

#[cfg(not(target_os = "macos"))]
pub fn window_state(_title: &str) -> Option<String> {
    None
}

/// 每帧从 `logic()` 调（**不在绘制闭包里**：223 那版在 AppKit `drawRect` 内裸调
/// `setPresentationOptions`，系统一抛 Objective-C 异常就穿到不能 unwind 的边界直接 abort）。
/// 系统若拒绝，接住只记一条 warn，不许崩。
#[cfg(target_os = "macos")]
pub fn pump_chrome(capturing: bool) {
    use std::sync::atomic::Ordering;
    match chrome_action(
        capturing,
        ACTIVE.load(Ordering::Relaxed),
        FAILED.load(Ordering::Relaxed),
    ) {
        ChromeAction::Keep => {}
        ChromeAction::Suppress => {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let opts = suppressed_options();
            let caught = objc2::exception::catch(move || {
                let app = NSApplication::sharedApplication(mtm);
                app.setPresentationOptions(opts);
                (
                    app.presentationOptions(),
                    app.currentSystemPresentationOptions(),
                    app.isActive(),
                )
            });
            match caught {
                Ok((readback, effective, active)) => {
                    ACTIVE.store(true, Ordering::Relaxed);
                    tracing::debug!(active, ?readback, ?effective, "遮罩期菜单栏已禁用");
                }
                Err(exc) => {
                    FAILED.store(true, Ordering::Relaxed);
                    let (name, reason) = describe_exception(exc.as_deref());
                    tracing::warn!(
                        name = %name,
                        reason = %reason,
                        "遮罩期菜单栏禁用被系统拒绝（本进程不再试）"
                    );
                }
            }
        }
        ChromeAction::Restore => {
            ACTIVE.store(false, Ordering::Relaxed);
            if let Some(mtm) = MainThreadMarker::new() {
                let caught = objc2::exception::catch(move || {
                    NSApplication::sharedApplication(mtm)
                        .setPresentationOptions(NSApplicationPresentationOptions::Default);
                });
                if caught.is_ok() {
                    tracing::debug!("遮罩结束，菜单栏恢复");
                } else {
                    tracing::warn!("遮罩结束，菜单栏恢复时系统抛了异常");
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn pump_chrome(_capturing: bool) {}

/// 整条收走（`HideMenuBar`）且把菜单键一起禁（`DisableAppleMenu`）：顶边不再唤出、
/// 苹果图标按下不再弹菜单。冻结画面本来就画着菜单栏，看不出缺。
/// `HideMenuBar` 必须配 `HideDock`：系统规定单给 `HideMenuBar` 会抛
/// `NSInvalidArgumentException`——reason 关键句 "HideMenuBar specified without
/// HideDock"（2026-12-03 真机日志 728 行抓到原话），整条调用被拒、菜单栏根本没收走。
/// 于是遮罩期把 Dock 一并收走（冻结画面里本来就画着它，同样看不出缺），结束后一起恢复。
/// 用 `.union()` 不用 `|`：`|` 不是 const，这一手要在 `const fn` 里给。
#[cfg(target_os = "macos")]
const fn suppressed_options() -> NSApplicationPresentationOptions {
    NSApplicationPresentationOptions::HideMenuBar
        .union(NSApplicationPresentationOptions::DisableAppleMenu)
        .union(NSApplicationPresentationOptions::HideDock)
}

/// 把系统抛的异常读成人话：是 `NSException` 就取 name/reason，取不到/不是就
/// 分别写"<非 NSException>"/空串。`Exception::name()/reason()` 不是 pub
/// （objc2 `exception.rs:146/152`），要自己对它发消息拿。
#[cfg(target_os = "macos")]
fn describe_exception(exc: Option<&objc2::exception::Exception>) -> (String, String) {
    use objc2::msg_send;
    use objc2_foundation::NSString;
    let Some(exc) = exc else {
        return ("<非 NSException>".to_string(), String::new());
    };
    let name: Option<Retained<NSString>> = unsafe { msg_send![exc, name] };
    let reason: Option<Retained<NSString>> = unsafe { msg_send![exc, reason] };
    (
        name.map_or_else(|| "<非 NSException>".to_string(), |s| s.to_string()),
        reason.map_or_else(String::new, |s| s.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::{ChromeAction, chrome_action};

    /// 下发的那一手必须是"整条收走 + 连苹果菜单一起禁"，不许回到自动隐藏那一档：
    /// 自动隐藏把栏挪走却留着热区，苹果图标一带起笔照样弹系统菜单（D-54 两轮真机复报）。
    #[cfg(target_os = "macos")]
    #[test]
    fn suppressed_options_take_the_bar_away_instead_of_auto_hiding_it() {
        use objc2_app_kit::NSApplicationPresentationOptions;
        let opts = super::suppressed_options();
        assert!(
            opts.contains(NSApplicationPresentationOptions::HideMenuBar),
            "必须整条收走：顶边不许再唤出"
        );
        assert!(
            opts.contains(NSApplicationPresentationOptions::DisableAppleMenu),
            "苹果菜单键必须一起禁，否则起笔那一下还是系统先应"
        );
        assert!(
            opts.contains(NSApplicationPresentationOptions::HideDock),
            "系统规定 HideMenuBar 必须配 HideDock：少了它整个调用被 NSInvalidArgumentException 拒绝、菜单栏根本没收走（2026-12-03 真机 reason 原话：HideMenuBar specified without HideDock）"
        );
        assert!(
            !opts.contains(NSApplicationPresentationOptions::AutoHideMenuBar),
            "不许回到自动隐藏：那档留着热区，就是 D-54 的半个根因"
        );
    }

    /// D-53 那版的教训：它拿一个"要隐藏"的开关当状态，恢复端每帧无条件消费，
    /// **下一帧就把菜单栏恢复了**，抑制只活一帧——所以苹果菜单一直照弹。
    /// 判定必须跟着"截图期"这个事实走，不跟着一帧就被冲掉的旗子走。
    #[test]
    fn chrome_follows_the_capture_state_not_a_one_frame_flag() {
        assert_eq!(
            chrome_action(true, false, false),
            ChromeAction::Suppress,
            "进截图期且还没禁成：禁用一次"
        );
        assert_eq!(
            chrome_action(true, true, false),
            ChromeAction::Keep,
            "已禁成的帧不动：每帧重发既浪费又给系统刷存在感"
        );
        assert_eq!(
            chrome_action(true, false, true),
            ChromeAction::Keep,
            "failed 不重试：系统拒一次就不再每帧刷同一条拒绝日志"
        );
        assert_eq!(
            chrome_action(true, true, true),
            ChromeAction::Keep,
            "failed 优先：不再试就没有新动作"
        );
        assert_eq!(
            chrome_action(false, true, false),
            ChromeAction::Restore,
            "截图期结束且禁用还挂着：恢复一次"
        );
        assert_eq!(
            chrome_action(false, true, true),
            ChromeAction::Restore,
            "恢复不看 failed：禁成过就还回去"
        );
        assert_eq!(
            chrome_action(false, false, false),
            ChromeAction::Keep,
            "没截图又没禁用过：什么都不动"
        );
        assert_eq!(
            chrome_action(false, false, true),
            ChromeAction::Keep,
            "系统拒过且从没禁成过：没有可恢复的东西"
        );
    }

    /// 代码形状：chrome 只许归 `logic()` 每帧的泵管。绘制闭包（AppKit `drawRect` 内）
    /// 不许再碰表现选项——223 那版在那里裸调，系统抛 Objective-C 异常穿到不能 unwind
    /// 的边界直接 abort；旧的一帧消费式恢复也必须删干净。
    #[test]
    fn chrome_is_pumped_from_logic_not_from_the_draw_closure() {
        let selection = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            !selection.contains("suppress_chrome"),
            "绘制闭包不许再藏一份 chrome 下发：那一版在 drawRect 内裸调，系统抛异常直接 abort"
        );
        let app = include_str!("../app.rs");
        assert!(
            app.contains("pump_chrome("),
            "chrome 必须由 logic() 每帧泵，不在遮罩的绘制闭包里"
        );
        assert!(
            !app.contains("restore_chrome"),
            "旧的一帧消费式恢复必须删干净（D-53 那版下一帧就把菜单栏恢复了）"
        );
    }
}
