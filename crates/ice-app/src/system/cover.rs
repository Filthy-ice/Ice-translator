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
use objc2_app_kit::{NSApplication, NSWindow};

/// 一次"盖住整块屏"的请求结果。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cover {
    /// 窗此刻实际的矩形（**全局点坐标**，AppKit 那侧读回来的）。
    /// 注意它比那块屏**在顶上多出 [`TOP_OVERHANG`] 一截**——换算屏幕坐标不许直接拿它当屏。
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
    let want = rect_of(overhang(target));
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
/// **102**：本机窗口服务器实测档位（12-07 观察器）——菜单栏两扇（每屏一条）在 **24**、
/// 状态栏那些小条在 **25**、系统菜单的弹层在 **101**。遮罩停在 25 时，角上被唤出的那层菜单
/// 画在幕布**之上**——这就是 D-54 追了五轮的那一下。与弹层同档（101）谁压谁只看排序，
/// 不算修好，所以取 102。
///
/// 这一档**不吃 `ICE_COVER_LEVEL` 之类的开关**：12-07 拿 500／1000 逐档量过，档位换不来屏顶
/// 那一条带的点击（换的是别的东西），那一条靠 [`TOP_OVERHANG`] 解决。留开关只会让人以为还能调。
#[cfg(target_os = "macos")]
fn cover_level() -> objc2_app_kit::NSWindowLevel {
    102
}

/// 幕布向**屏顶之外**探出的点数（D-54 第六轮，12-07 真机量出来的形状）。
///
/// 为什么要探出去：屏最上那一条带属于菜单栏的事件区，**任何层级**都不把按下交给我们——
/// 102／500／1000 三档逐点试过，贴着 `y=0` 那行按下在我们的日志里一行读数都没有，
/// 同一位置往下 13 点就正常进来（`here=[992.5 12.9] → 框选`）。抬层换不来那一行。
/// 探出去之后，屏的 `y=0` 落在窗口的第 `TOP_OVERHANG` 行——**不再是窗自己的最上一行**，
/// 菜单栏那一条带就没东西可拦了。其余三边不存在这个问题（左／右／下贴着最外一行都拿到了按下）。
///
/// 代价只有一条，且必须同侧承担：窗口比屏高了这一截，屏的内容在窗口里整体下移，
/// 所以 `selection::show` 里那块 `Field` 的原点要按同一个常数内缩，
/// 不然裁剪与贴图就一起偏（与 CHG-009 事实 22「整体偏 63 像素」同一形状）。
/// 两侧共用这一个常数，`the_field_insets_by_the_same_overhang` 钉住不许各自另写数字。
pub const TOP_OVERHANG: f32 = 10.0;

/// 把那块屏**只往上调** [`TOP_OVERHANG`]：AppKit 原点在左下，所以高度加、`origin.y` 不动。
#[cfg(target_os = "macos")]
fn overhang(target: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(
        target.min,
        egui::vec2(target.width(), target.height() + TOP_OVERHANG),
    )
}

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

#[cfg(test)]
mod tests {
    /// D-54 的定案档位：遮罩要压过**系统菜单的弹层**，不是只压过菜单栏本身。
    /// 本机窗口服务器实测（12-07 观察器）：菜单栏两扇（每屏一条）24、状态栏小条 25、
    /// 菜单弹层 101。遮罩停在 25 时，101 那一层画在幕布**之上**——他看到的
    /// "左上角一起笔就弹苹果菜单"就是那一层，而不是菜单栏没盖住。
    /// 与弹层同档（101）谁压谁只看排序，不算修好，所以取 102。
    #[cfg(target_os = "macos")]
    #[test]
    fn the_mask_outranks_the_system_menu_popup_layer() {
        assert_eq!(
            super::cover_level(),
            102,
            "遮罩必须压在菜单弹层(101)之上，抬到 25（菜单栏+1）那一档压不住弹层"
        );
    }

    /// 幕布**只往屏顶之外探**，另外三边一动不动。
    /// 探出去的那一截在屏外，用户看不见；它换来的东西是"屏最上那一行不再是窗口的最上一行"，
    /// 也就是屏顶那条带的按下能进我们这扇窗（D-54 第六轮）。
    /// 反过来若把 `origin.y` 也减了，窗口就会往屏**下**挪，冻结图整体偏移——这条钉住形状。
    #[cfg(target_os = "macos")]
    #[test]
    fn the_mask_grows_upward_only() {
        let screen =
            egui::Rect::from_min_size(egui::pos2(-1920.0, 0.0), egui::vec2(1920.0, 1200.0));
        let want = super::overhang(screen);
        assert_eq!(want.min, screen.min, "下缘不许动：动了就是整张图往上偏");
        assert_eq!(want.width(), screen.width(), "左右不许动");
        assert_eq!(
            want.height() - screen.height(),
            super::TOP_OVERHANG,
            "只许在顶上探出 TOP_OVERHANG 这一截"
        );
    }

    /// 窗口比屏高了那一截，屏的内容在窗口里就整体下移。**画与裁都必须按同一个常数内缩**，
    /// 两侧各写一个数字就是"偏 63 像素"那一类查不出根的缺陷（CHG-009 事实 22 同一形状）。
    #[test]
    fn the_field_insets_by_the_same_overhang() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("cover::TOP_OVERHANG"),
            "遮罩那块 Field 的内缩必须引用 cover 那一个常数，不许另写数字"
        );
    }

    /// 截图期**不下发任何系统表现选项**（收菜单栏／禁苹果菜单／收 Dock 整条路作废）。
    /// 观察器拍到的因果链：我们一收，系统就在他把鼠标顶到上缘时把菜单栏唤回来，
    /// 弹的是**当时前台那个应用**的苹果菜单（实测归属＝访达，不是我们）——
    /// "自己藏栏"本身就是那条唤出路的开关。抬够层以后幕布压在弹层之上，也不需要它了。
    #[test]
    fn the_mask_never_touches_the_system_chrome() {
        let sources = [
            (
                "cover.rs",
                crate::system::implementation_lines(include_str!("cover.rs")),
            ),
            (
                "app.rs",
                crate::system::implementation_lines(include_str!("../app.rs")),
            ),
            (
                "selection.rs",
                crate::system::implementation_lines(include_str!("selection.rs")),
            ),
        ];
        for (name, code) in sources {
            assert!(
                !code.contains("setPresentationOptions"),
                "{name} 里不许再下发表现选项：截图期改系统菜单栏正是 D-54 那条唤出路"
            );
        }
    }
}
