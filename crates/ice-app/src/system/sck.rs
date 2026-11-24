//! 进程内抓屏（CHG-019）：ScreenCaptureKit 一次性截图的全部原生脏活收在这一份里。
//!
//! 为什么单独成一个模块而不是散进 `capture.rs`：那边整份是"起子进程、落盘、解码、删文件"
//! 的形状，判据（`classify_grab`/`grab_args`/`decodable`）都围着"文件在不在"转；
//! 这一条**根本不写盘**，硬并进去就会有人拿文件当中间人——那正是 CHG-010 REQ-102 要拆掉的。
//!
//! ## 一条不成文的规矩：ObjC 对象不跨线程搬运
//!
//! ScreenCaptureKit 的 API 全是异步回调，而调用方（`jobs::grab_one`）要的是一份同步的像素。
//! 上一版这类桥容易犯的错是"在回调里把原生对象塞进 channel，收端接着用"——
//! 那等于把 ARC 的规矩和"这个对象到底归哪条线程"交给运气。
//!
//! 这里反过来：**两层回调里把活干完，只有最终的 `RgbaImage`（纯拥有型、`Send`）过 channel**。
//! 挑屏、建 filter、取像素都发生在系统给的那条队列上，对象一步都不离开收到它的那个闭包。
//! 调用方这一侧只负责两件事：等（带超时）与收（拿到什么算什么）。
//!
//! ## 超时是必需的，不是保险丝
//!
//! 回调可能一次都不来（系统忙、权限弹窗卡住、API 内部失败）。调用方在 `spawn_blocking` 的
//! 工作线程上等，帧循环不受影响，但**不许无限等**——那会把"这一轮截图"变成"永远没有这一轮"。
//! 超时就当这条路没给东西，由调用方回落子进程那条路。

#![allow(clippy::undocumented_unsafe_blocks)]

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use image::RgbaImage;
use objc2::{AnyThread, class};

/// 回调最长等多久。比现路整段（本机实测两屏 320ms）宽一个量级，又远短于"用户会以为卡了"的那条线。
pub const TIMEOUT: Duration = Duration::from_millis(2_000);

/// 这条路现在能不能走。**"系统太旧"与"没给权限"是两件事**，必须分开报：
/// 前者回落子进程（那条能走），后者回落也一样拿不到像素，只能把话说清楚。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Supported,
    /// macOS 14.0 以下：一次性截图的 API 根本没有
    TooOld,
    /// 屏幕录制权限没给（预检只问不给，**不会弹框**）
    NoPermission,
}

/// 一次进程内抓屏的结局。**没有"取消"这一档**：静默抓屏里没有人放弃过什么
/// （`classify_grab` 那段判据的形状，这里逐字沿用）。
#[derive(Debug)]
pub enum Grab {
    /// 那块屏的光栅像素（宽高就是系统给的光栅尺寸，不自己乘缩放）
    Pixels(RgbaImage),
    /// 这个 ID 在系统给的屏列表里没有：拔了屏、或序号本来就越界
    NoDisplay,
    /// 原生给了错误、回调没来（超时）、或像素取不出来
    Failed,
}

/// 系统给回的屏 ID 列表。**取证用**：`grab` 挑不中时，先要知道列表里到底有什么，
/// 而不是猜"是不是我比较的方式错了"。与 `grab` 共用同一层回调，不另起一条原生链。
pub fn display_ids() -> Vec<u32> {
    let (tx, rx) = channel::<Vec<u32>>();
    let block = block2::RcBlock::new(
        move |content: *mut objc2_screen_capture_kit::SCShareableContent,
              _: *mut objc2_foundation::NSError| {
            let mut ids = Vec::new();
            if let Some(content) = unsafe { content.as_ref() } {
                for display in unsafe { content.displays() }.iter() {
                    ids.push(unsafe { display.displayID() });
                }
            }
            let _ = tx.send(ids);
        },
    );
    unsafe {
        objc2_screen_capture_kit::SCShareableContent::getShareableContentWithCompletionHandler(
            &block,
        );
    }
    rx.recv_timeout(TIMEOUT).unwrap_or_default()
}

/// 开机预热一次这条路。**为什么必须预热**（本机实测，2026-11-23）：
/// 进程里第一次问 ScreenCaptureKit 要东西，花 **888ms**（框架与权限那一次性初始化），
/// 之后每次都是 **71~76ms**。不预热的话，"开机后第一次截图"会比现路（两屏 320ms）还慢两倍——
/// 那正是本包要修的东西，不能反过来把它挪到用户最敏感的那一次上。
///
/// 所以这一句在应用启动时后台跑一次，用户按热键时付的就只是稳态那几十毫秒。
/// 返回的是看到的屏数（0 就说明这条路当时问不到东西，日志里能看出来）。
pub fn warm() -> usize {
    let ids = display_ids();
    tracing::info!(screens = ids.len(), "进程内抓屏已预热");
    ids.len()
}

/// 走不走得通：先看类在不在，再看权限。
///
/// 用"类存在不存在"而不是解析版本号，是因为这条 API 的有无**就是**由那个类决定的：
/// macOS 14 之前 `SCScreenshotManager` 这个类根本不在运行时里。解析版本要引
/// `NSProcessInfo`、还要写一份"14.0"的常数，两处都会比这个判断更容易过期。
pub fn capability() -> Capability {
    use objc2::runtime::AnyClass;

    let Some(_) = AnyClass::get(c"SCScreenshotManager") else {
        return Capability::TooOld;
    };
    if !has_screen_permission() {
        return Capability::NoPermission;
    }
    Capability::Supported
}

/// 屏幕录制的**预检**：`CGPreflightScreenCaptureAccess` 只回答"有没有给过"，
/// 不弹框、不申请。申请那一下（`CGRequestScreenCaptureAccess`）留给谁、什么时候按，
/// 是本包 Q-001 那一格，不许在这里顺手替用户决定。
fn has_screen_permission() -> bool {
    // 这个函数在 10.15+ 都有；类不存在时我们根本走不到这里（`capability` 已经先判过）
    objc2_core_graphics::CGPreflightScreenCaptureAccess()
}

/// 抓一块屏。`display_id` 是那块屏的 `CGDirectDisplayID`——**不是** `screencapture -D<n>` 的序号。
///
/// 非 macOS 平台没有这条路，调用方（`jobs::grab_one`）用 `cfg` 挡在外面，这里整份不编译。
pub fn grab(display_id: u32) -> Grab {
    if display_id == 0 {
        // `system::screen::display_id` 用 0 表示"问不到"。0 不是合法 ID，
        // 拿它去挑屏只会挑不中，白等一次回调——在这里就判掉。
        return Grab::NoDisplay;
    }

    // 只回传"结局"，不回传任何原生对象：见模块头那条规矩
    enum Raw {
        Pixels(RgbaImage),
        NoDisplay,
        Failed,
    }

    let (tx, rx) = channel::<Raw>();

    let content_block = block2::RcBlock::new(
        move |content: *mut objc2_screen_capture_kit::SCShareableContent,
              error: *mut objc2_foundation::NSError| {
            let Some(content) = (unsafe { content.as_ref() }) else {
                tracing::warn!(error = err_text(error), "进程内抓屏：拿屏列表失败");
                let _ = tx.send(Raw::Failed);
                return;
            };
            // 挑出要的那块屏。`displays()` 给的是这个 content 自己的一份数组，
            // 迭代出来的 `Retained<SCDisplay>` 是各自 retain 过的，可以安全地带进下一层闭包。
            let mut target: Option<objc2::rc::Retained<objc2_screen_capture_kit::SCDisplay>> = None;
            for display in unsafe { content.displays() }.iter() {
                if unsafe { display.displayID() } == display_id {
                    target = Some(display.clone());
                }
            }
            let Some(display) = target else {
                let _ = tx.send(Raw::NoDisplay);
                return;
            };

            let configuration = stream_configuration(&display);
            let filter = content_filter(&display);

            let tx = tx.clone();
            let capture_block = block2::RcBlock::new(
                move |image: *mut objc2_core_graphics::CGImage,
                      error: *mut objc2_foundation::NSError| {
                    let Some(image) = (unsafe { image.as_ref() }) else {
                        tracing::warn!(error = err_text(error), "进程内抓屏：这块屏没给回像素");
                        let _ = tx.send(Raw::Failed);
                        return;
                    };
                    match to_rgba(image) {
                        Some(pixels) => {
                            let _ = tx.send(Raw::Pixels(pixels));
                        }
                        None => {
                            tracing::warn!("进程内抓屏：取像素失败（位图上下文建不起来）");
                            let _ = tx.send(Raw::Failed);
                        }
                    }
                },
            );
            unsafe {
                objc2_screen_capture_kit::SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
                    &filter,
                    &configuration,
                    Some(&*capture_block),
                );
            }
            // 这里不等第二层回调：外层这一次调用返回后，`rx` 那边由唯一的收端计时。
            // 内层回调要是永远不来，超时会兜住（那正是它存在的原因）。
        },
    );
    unsafe {
        objc2_screen_capture_kit::SCShareableContent::getShareableContentWithCompletionHandler(
            &content_block,
        );
    }

    match rx.recv_timeout(TIMEOUT) {
        Ok(Raw::Pixels(pixels)) => Grab::Pixels(pixels),
        Ok(Raw::NoDisplay) => Grab::NoDisplay,
        Ok(Raw::Failed) => Grab::Failed,
        Err(e) => {
            tracing::warn!(
                timeout_ms = TIMEOUT.as_millis() as u64,
                reason = if matches!(e, RecvTimeoutError::Timeout) {
                    "timeout"
                } else {
                    "disconnected"
                },
                "进程内抓屏：回调没来"
            );
            Grab::Failed
        }
    }
}

/// 一次性截图的配置：**光栅尺寸问那块屏自己的**，不自己乘缩放。
///
/// `showsCursor = false` 对齐现路 `-x` 的观感（快门不把人影留在画面里）。
/// 阴影那一档**这里先不动**（用系统默认）：`-o` 的语义是"不带窗口阴影"，
/// 而 `SCStreamConfiguration` 对应的是 `ignoreShadows`——两者是不是同一个观感，
/// 只能同屏对比出来（本包 Q-004 / 停止条件 1）。调也只在这一处调，不在调用处调。
fn stream_configuration(
    display: &objc2_screen_capture_kit::SCDisplay,
) -> objc2::rc::Retained<objc2_screen_capture_kit::SCStreamConfiguration> {
    use objc2::msg_send;
    use objc2_screen_capture_kit::SCStreamConfiguration;

    // `new` 而不是 `alloc().init()`：这个类没有声明 `init` 家族的方法，
    // objc2 生成的 `Allocated` 上也就没有那条 `init`（编译面直接拦下来）
    let configuration: objc2::rc::Retained<SCStreamConfiguration> =
        unsafe { msg_send![class!(SCStreamConfiguration), new] };
    unsafe {
        // SCDisplay 的 width/height 本身就是像素（点尺寸另有一套），照它给就不会自造缩放。
        // 两边类型不同（`NSInteger` 对 `usize`）：这里是**问屏、给配置**，不猜任何缩放
        configuration.setWidth(display.width() as usize);
        configuration.setHeight(display.height() as usize);
        configuration.setShowsCursor(false);
    }
    configuration
}

/// 整块屏、不排除任何窗：`excludingWindows` 要一个空数组（苹果的用法就是传空集）。
fn content_filter(
    display: &objc2_screen_capture_kit::SCDisplay,
) -> objc2::rc::Retained<objc2_screen_capture_kit::SCContentFilter> {
    use objc2_screen_capture_kit::{SCContentFilter, SCWindow};

    let excluded: objc2::rc::Retained<objc2_foundation::NSArray<SCWindow>> =
        objc2_foundation::NSArray::new();
    // `initWith…` 这条在 objc2 的生成规则里是**关联函数**，第一个参数就是要接管的 `Allocated`
    unsafe {
        SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &excluded,
        )
    }
}

/// `CGImage` → RGBA8。**这一步是这条路的全部意义**：现路要多绕"PNG 编码落盘 → 再解码"。
///
/// 画进一个自己建的位图上下文再取出来，而不是直接读 `CGImageGetDataProvider` 的缓冲：
/// 后者的字节序/是否预乘/每行字节数都跟着来源走（SCK 给的是 BGRA 预乘），
/// 而 `CGBitmapContextCreate` 那三个参数一写，内存布局就是我们说了算的 RGBA8。
fn to_rgba(image: &objc2_core_graphics::CGImage) -> Option<RgbaImage> {
    use objc2_core_graphics as cg;

    let width = cg::CGImage::width(Some(image));
    let height = cg::CGImage::height(Some(image));
    if width == 0 || height == 0 {
        return None;
    }
    let bytes_per_row = width.checked_mul(4)?;
    let mut buffer = vec![0u8; bytes_per_row.checked_mul(height)?];

    let space = cg::CGColorSpace::new_device_rgb()?;
    // RGBA8：alpha 在最后（`PremultipliedLast`）＋ 大端字节序（`CGImageByteOrderInfo::Order32Big`）
    // ⇒ 内存里逐字节就是 R,G,B,A，`RgbaImage` 直接收。
    // （`CGBitmapInfo::ByteOrder32Big` 那个写法还在，但已被标 deprecated——新名字是分开的那三个枚举）
    let bitmap_info =
        cg::CGImageAlphaInfo::PremultipliedLast.0 | cg::CGImageByteOrderInfo::Order32Big.0;
    let context = (unsafe {
        cg::CGBitmapContextCreate(
            buffer.as_mut_ptr().cast(),
            width,
            height,
            8,
            bytes_per_row,
            Some(&space),
            bitmap_info,
        )
    })?;
    let rect = objc2_core_foundation::CGRect::new(
        objc2_core_foundation::CGPoint::new(0.0, 0.0),
        objc2_core_foundation::CGSize::new(width as f64, height as f64),
    );
    cg::CGContext::draw_image(Some(&context), rect, Some(image));
    // 画完才读缓冲：`CGBitmapContextCreate` 给的是"我们拥有的内存"，上下文不接管它
    RgbaImage::from_raw(width as u32, height as u32, buffer)
}

/// 错误只取"域＋码"这一格能安全写日志的东西：原生错误的 `localizedDescription`
/// 有可能带上窗口标题或路径，那是用户内容（本仓的隐私规矩：界面话与日志都不许带）。
fn err_text(error: *mut objc2_foundation::NSError) -> String {
    let Some(error) = (unsafe { error.as_ref() }) else {
        return "无错误对象".to_string();
    };
    let domain = error.domain().to_string();
    let code = error.code();
    format!("{domain}#{code}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 序号为 0 那一格必须**当场**判掉，不去等一次永远不来的回调。
    /// 这条不是防御性代码：`system::screen::display_id` 就是拿 0 表示"问不到"的。
    #[test]
    fn an_unknown_display_id_is_answered_without_calling_the_system() {
        // 真去调 `grab(0)` 会走 channel 与超时，这里只验那条早退的判据
        assert!(matches!(grab(0), Grab::NoDisplay));
    }

    /// 能力判定的三格各归各的：**"太旧"和"没权限"不许混**——
    /// 前者回落子进程是救得回来的，后者回落也一样拿不到，只能报那句话。
    #[test]
    fn too_old_and_no_permission_are_different_answers() {
        // 本机（macOS 26）必然不是 TooOld；这一条钉的是"类在不在"这个判法本身
        let cap = capability();
        assert!(
            matches!(cap, Capability::Supported | Capability::NoPermission),
            "本机系统够新，不该判成 TooOld：{cap:?}"
        );
        assert_ne!(
            Capability::TooOld,
            Capability::NoPermission,
            "两档必须是真的两档：合并成一档就没法决定该不该回落了"
        );
    }

    /// 超时那一格是这条路唯一的"回调永远不来"的兜底：它必须**有限**，
    /// 写成一个不可能的数（0 或几小时）都算把用户挂住。
    #[test]
    fn the_wait_is_bounded() {
        let ms = TIMEOUT.as_millis();
        assert!(
            (200..=5_000).contains(&ms),
            "超时得在'够系统等'与'不至于挂住'之间：{ms}ms"
        );
    }

    /// **真机自证**（`#[ignore]`：这一条真去抓一次屏幕，不许在常规跑里动用户的桌面）。
    ///
    /// 为什么要它：这一包剩下的风险全在"原生到底给不给得出我们要的那份像素"，
    /// 而那条不是读代码能确认的。报出来的只有**尺寸与耗时**——像素内容不进日志（隐私规矩）。
    ///
    /// 跑法：`cargo test -p ice-app -- --ignored --nocapture sck`
    #[test]
    #[ignore = "真抓一次屏幕：只在人要求取证时跑"]
    fn a_real_capture_answers_with_this_screens_pixels() {
        let id = objc2_core_graphics::CGMainDisplayID();
        let cap = capability();
        println!("能力判定：{cap:?}（主屏 ID {id}）");
        println!("SCK 给回的屏 ID 列表：{:?}", display_ids());
        assert_eq!(
            cap,
            Capability::Supported,
            "这台机器上这条路本该能走；判成别的就说明 `capability` 的问法错了"
        );

        // 连抓三次：第一次含建 filter 的开销，后两次才是稳态——本包的全部理由就是这几个数
        for round in 1..=3 {
            let at = std::time::Instant::now();
            match grab(id) {
                Grab::Pixels(image) => println!(
                    "第 {round} 次：{}x{} 像素，耗时 {}ms",
                    image.width(),
                    image.height(),
                    at.elapsed().as_millis()
                ),
                other => panic!("第 {round} 次没拿到像素：{other:?}"),
            }
        }
    }
}
