//! 选区层（CHG-010 REQ-102 / REQ-104 / REQ-105）。
//!
//! **这个模块里不许有"问屏幕"的动作。** 一扇遮罩盖住的就是**一块屏**，所以本模块的坐标
//! 一律是"那块屏的矩形 + 该屏内的点"，它既不知道有几块屏、也不去读全局鼠标——那些都在
//! `app.rs` 与 `cover.rs` 那一侧。这么切有三个理由，每个都是这仓踩过的坑：
//! 1. 状态机与几何要能在无头里被断言（探针只能证明机制，证不了"擦过去不该选中"这类判断）；
//! 2. 副屏的**负坐标**（本机实测第二块屏挂在 `(-1920,-120)`）只有在"传进来的那块矩形"这条路上
//!    才是自然成立的；自己拿 `screen.size()` 拼一次，负 x 就从"不是 bug"变成"看不见的那一屏"；
//! 3. **点 → 物理像素的换算只许存在一处**（[`Field::to_pixels`]）。CHG-009 事实 22 已经演示过
//!    两处各除一次或都忘了除的现场：贴图大一倍、文字层整体错位。

use crate::system::annotate::{
    AnnoObject, BADGE_RADIUS, LineStyle, MOSAIC_BLOCK_PT, ObjectList, PALETTE, Shape, TEXT_SIZE,
    THICKNESS, dash_segments, render_excluding, text_lines,
};
use crate::system::bar::{self, GAP};
use crate::system::wake_root;
use egui::{Id, Pos2, Rect, Vec2, pos2};
use ice_core::document::PixelRect;
use ice_vision::paint::FileMetrics;
use ice_vision::typeset::LINE_HEIGHT_RATIO;

/// 一次拖选期间的临时状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// 还没有按下
    Idle,
    /// 按下了、还在拖
    Dragging,
    /// 松手了，选区停在原地等确认（REQ-102 的那句"确认之前不落地"就靠这一格存在）
    Ready,
    /// 确认。终态：帧循环据此去裁、去落盘、去钉住
    Confirmed,
    /// 取消。终态：什么都不留
    Cancelled,
}

/// 一次按下落在哪。**这是全局唯一一处这个判定**（REQ-102：空白 / 框内 / 八个把手之一）。
///
/// 顺序是死的：把手优先于框内。反过来的话右下角那个点会先被判成"框内移动"，
/// 于是八个把手里靠内的那一圈永远点不到——而这种缺陷在无头里测得出来，别调手感。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// 框外的空白处：按下就是"开始一个新的框"
    Blank,
    /// 框内：按下是"挪整个框"
    Inside,
    /// 八个把手之一，编号见 [`HANDLE_COUNT`] 与 [`handle_center`]
    Handle(u8),
}

/// 八个把手：0=nw 1=n 2=ne 3=e 4=se 5=s 6=sw 7=w。
pub const HANDLE_COUNT: u8 = 8;

/// 把手的命中半径（点）。**探针量到的是"事件进得来、判定按预期分岔"，不是手感**：
/// `CGEventPost` 的注入件按下坐标本身就偏上百个点，拿它判半径是伪证据（spec.md 事实 6）。
/// 这一档的最终值归走查 W-6.1，改动只许改这里。
pub const HANDLE_RADIUS: f32 = 10.0;

/// 把手画出来的边长（点）。**画的大小与命中的半径是两件事**：命中仍是 [`HANDLE_RADIUS`]
/// 那一档（W-6.1 定），这里只管它看起来多大。它有一半探在选区外，所以会吃掉 [`GAP`]
/// 那道缝——下面那条编译期断言就是不许它探进药丸里。
pub const HANDLE_SIZE: f32 = 6.0;

/// "按下到抬起没挪动多少算单击"的阈值（点）。REQ-108 的"单击截整窗"与 REQ-102 的
/// "拖动=自由矩形"共用这一条判据，两处不许各写一个数。
pub const CLICK_SLOP: f32 = 3.0;

/// "抬手时手上那块**退化到几乎没有**，就当它是一次单击"的上限（点）。
///
/// 为什么还要这一条：`CLICK_SLOP` 只量位移，而快速"啪"一下几乎必然带几像素位移
/// （用户 2026-11-23："瞬间松开，结果没有选到对应的窗口"）。那种一小下会被判成
/// "拖了一个几像素的框"——于是既没认到窗，那个肉眼几乎看不见的小框还留在手上，
/// 而认窗与高亮都要求"这一轮还没框"，之后每次点击就全被堵死，只能 esc 重来。
/// 真拖出去的框任一边都是几百点，误伤不到。
pub const CLICK_TAP_MAX_PT: f32 = 24.0;

/// 快速甩动那一档：按住**不超过这么久（秒）**就按单击处理，即使手上的块比上条大一些。
/// 为什么必须加这一维：只按尺寸判永远在猜"手抖了多少"，而"移动到目标上顺手一按"这种点法，
/// 指针在按住的那 50~150 毫秒里一直在动，块能拖到几十点——12 点、24 点都拦不住
/// （用户 2026-11-23 第二次报："框选还是太灵敏了，我点击还是会识别为框选选择"）。
/// 时长是更硬的证据：真想裁一块的人，按下到松手通常远不止四分之一秒。
pub const CLICK_TAP_MAX_SEC: f32 = 0.25;

/// 上面那一档允许的块上限（点）：再大就是真想裁一块，不许当单击。
pub const CLICK_TAP_FLICK_PT: f32 = 120.0;

/// **"这一笔算不算单击"——全模块唯一一处判据**（D-59 收口）。
/// 抬手还框（[`Selection::settle_tap`]）与亮窗直选（[`window_take_on_release`]）都问它。
/// 先前直选那一支自己写了一条"按住 < 0.5 秒"，**没问手上下拖出来的框有多大**——
/// 0.384 秒足够拖出一整块（真机读数 `块=788.5点 按住=0.570秒` 与 0.384 秒那一笔），
/// 于是他在认出来的窗里框选，交出去的却是那一扇整窗。两条路各写一套数就是这么分叉的。
fn counts_as_single_click(held_sec: f32, side: f32) -> bool {
    side <= CLICK_TAP_MAX_PT || (held_sec <= CLICK_TAP_MAX_SEC && side <= CLICK_TAP_FLICK_PT)
}

/// 抬手时"这一笔要按整扇窗直选"的完整判据：**先是真单击**（见 [`counts_as_single_click`]，
/// 手上下拖出过一块就不算），再要求抬手仍在按下时那扇窗的近旁（48 点容差，给"点在窗标题上、
/// 松手滑下一点"留的余量）。
fn window_take_on_release(held_sec: f32, box_side: f32, here: Pos2, wr: Rect) -> bool {
    counts_as_single_click(held_sec, box_side) && wr.expand(48.0).contains(here)
}

/// 压暗那一档（选区之外整体乘到这个亮度）。55% 是 某截图工具 那个量级的默认（Q-005），
/// 只有用户的眼睛能定，改这一格不动任何逻辑。
pub const DIM: u8 = 140;

/// 认出的那扇窗的边色（REQ-108）。与选区的白边分开：白边是"我自己框的"，
/// 这一圈是"系统替我认的，单击就拿走"，两种含义不该用同一种颜色说。
pub const HOVER_EDGE: egui::Color32 = egui::Color32::from_rgb(90, 170, 255);

/// 一块屏 + 它的像素尺寸。**点↔像素的换算只能从这里过**（[`Field::to_pixels`]）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// 那块屏在**它自己窗口内**的矩形（点）。遮罩开窗时窗口与屏对齐，所以就是 0..尺寸
    pub bounds: egui::Rect,
    /// 那块屏的物理像素尺寸（抓回来的冻结帧就是它）
    pub px: Vec2,
}

impl Field {
    pub fn new(bounds: egui::Rect, px: Vec2) -> Self {
        Self { bounds, px }
    }

    /// 这块屏上"每点多少像素"。**唯一一处**除法。
    ///
    /// 返回 `None` 表示这块屏的尺寸不可信（零宽/零高）——调用方 SHALL 当作
    /// "这台机器拿不到画面"处理，SHALL NOT 把 scale 默认成 1.0：那是 CHG-009 事实 22
    /// 那句"看着 1:1 像是普遍规律"的另一种写法。
    pub fn scale(&self) -> Option<f32> {
        let w = self.bounds.width();
        let h = self.bounds.height();
        if w <= 0.0 || h <= 0.0 || self.px.x <= 0.0 || self.px.y <= 0.0 {
            return None;
        }
        // 横向纵向各算一次再核对： Retina 竖屏或缩放不一致时这里就会分歧，
        // 分歧了宁可判"换算不可信"，也不要裁出一张压扁的图。
        let sx = self.px.x / w;
        let sy = self.px.y / h;
        // 横纵不一致（旋转屏、非等比缩放）时不猜：判"换算不可信"，让调用方去说人话
        if (sx - sy).abs() > 0.01 {
            return None;
        }
        Some(sx)
    }

    /// 点矩形 → 像素矩形。**裁剪要用的物理像素只许由这个函数产出**（REQ-104）。
    ///
    /// 夹在屏内由 [`Field::clamp`] 先做过，这里只负责换算与"至少 1 像素"的兜底：
    /// 拖出一条线的选区不该裁出 0 宽的文件，那种文件后面识别链会给出"未发现文字"，
    /// 用户看到的是一句与他动作对不上的话。
    pub fn to_pixels(self, sel: Rect) -> Option<PixelRect> {
        let scale = self.scale()?;
        let sel = self.clamp(sel);
        let x = (sel.min.x - self.bounds.min.x) * scale;
        let y = (sel.min.y - self.bounds.min.y) * scale;
        let right = (sel.max.x - self.bounds.min.x) * scale;
        let bottom = (sel.max.y - self.bounds.min.y) * scale;
        Some(PixelRect::new(
            x.max(0.0),
            y.max(0.0),
            (right - x).max(1.0),
            (bottom - y).max(1.0),
        ))
    }

    /// 把矩形夹进这块屏，并保证 min ≤ max（副屏负坐标也走这一条）。
    pub fn clamp(&self, r: egui::Rect) -> egui::Rect {
        let x = |v: f32| v.clamp(self.bounds.min.x, self.bounds.max.x);
        let y = |v: f32| v.clamp(self.bounds.min.y, self.bounds.max.y);
        let (a, b, c, d) = (x(r.min.x), y(r.min.y), x(r.max.x), y(r.max.y));
        Rect::from_min_max(pos2(a.min(c), b.min(d)), pos2(a.max(c), b.max(d)))
    }
}

/// 第 `index` 号把手在矩形上的位置（点）。
pub fn handle_center(rect: egui::Rect, index: u8) -> egui::Pos2 {
    let [x0, y0, x1, y1] = [rect.min.x, rect.min.y, rect.max.x, rect.max.y];
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    match index {
        0 => pos2(x0, y0),
        1 => pos2(mx, y0),
        2 => pos2(x1, y0),
        3 => pos2(x1, my),
        4 => pos2(x1, y1),
        5 => pos2(mx, y1),
        6 => pos2(x0, y1),
        _ => pos2(x0, my),
    }
}

/// 一次按下落在哪（[`Grab`] 的顺序纪律：把手 → 框内 → 空白）。
pub fn grab(rect: Option<egui::Rect>, at: egui::Pos2, radius: f32) -> Grab {
    let Some(rect) = rect else { return Grab::Blank };
    for index in 0..HANDLE_COUNT {
        let center = handle_center(rect, index);
        if (at.x - center.x).abs() <= radius && (at.y - center.y).abs() <= radius {
            return Grab::Handle(index);
        }
    }
    if rect.contains(at) {
        Grab::Inside
    } else {
        Grab::Blank
    }
}

/// 这一帧的按下算不算"单击"（没挪动）。REQ-108 用它决定"截认出的那扇窗"。
pub fn is_click(from: egui::Pos2, to: egui::Pos2) -> bool {
    (to - from).length() <= CLICK_SLOP
}

/// 选区那一次的完整状态。**只有状态与纯方法，不读输入也不写盘。**
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub stage: Stage,
    /// 屏上的那块矩形（点）。`Ready`/`Confirmed` 时一定非空
    pub rect: Option<egui::Rect>,
    /// 按下那一点（拖新框与框内移动的锚点）。框内移动期间**不改写**：始终拿它和
    /// [`Self::grabbed`] 算绝对位移，按住的那一点才会一直贴在鼠标下。
    anchor: egui::Pos2,
    /// 这次按下抢到了什么
    grab: Grab,
    /// 这一帧有没有在拖
    dragging: bool,
    /// **框内按下那一刻**的矩形。移动永远从这份原始位置 +（当前点 − 按下点）算起，
    /// 不逐帧累加——累加写法在屏缘夹取之后会把抓取点漂掉（用户 2026-11-16 真机报的
    /// "左上角粘鼠标"就是把锚点记成了框角，D-43）。
    grabbed: Option<Rect>,
    /// **空白处按下之前**那块矩形。空白单击是"要鼠标底下那扇窗"（REQ-108），
    /// 不是"把上一个框弄没"——所以旧框先押着，真的拖起来了才丢。
    previous: Option<Rect>,
    /// 这次空白按下有没有真的拖出去过（超过 [`CLICK_SLOP`]）
    moved: bool,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            stage: Stage::Idle,
            rect: None,
            anchor: Pos2::ZERO,
            grab: Grab::Blank,
            dragging: false,
            grabbed: None,
            previous: None,
            moved: false,
        }
    }
}

impl Selection {
    /// 每次打开遮罩都从这一格起（Q-002：不记上一次的尺寸与位置）。
    pub fn fresh() -> Self {
        Self::default()
    }

    /// 按下。返回这次按下抢到了什么，帧循环据此决定这一帧要不要接管鼠标。
    pub fn press(&mut self, field: &Field, at: Pos2, radius: f32) -> Grab {
        let at = pos2(
            at.x.clamp(field.bounds.min.x, field.bounds.max.x),
            at.y.clamp(field.bounds.min.y, field.bounds.max.y),
        );
        self.grab = grab(self.rect, at, radius);
        self.anchor = at;
        self.dragging = true;
        self.stage = Stage::Dragging;
        match self.grab {
            // 空白处按下：旧框押着不丢，真拖出去了才算"新框顶掉旧框"
            Grab::Blank => {
                self.previous = self.rect;
                self.rect = Some(Rect::from_min_max(at, at));
                self.moved = false;
                self.grabbed = None;
            }
            // 框内按下：押住原始矩形，移动从它算绝对位移（抓取点不漂）
            Grab::Inside => {
                self.grabbed = self.rect;
            }
            Grab::Handle(_) => {
                self.grabbed = None;
            }
        }
        self.grab
    }

    /// 拖动中。`press` 之后每帧都可以调，一次算一步。
    ///
    /// `aspect`＝比例锁（REQ-006）：由调用方（`ToolState.aspect_lock`）传进来，
    /// 这台状态机**自己不留一份**——两处各存迟早分岔成"锁了但拖起来没锁"。
    pub fn drag(&mut self, field: &Field, to: Pos2, aspect: Option<f32>) {
        if !self.dragging {
            return;
        }
        let to = pos2(
            to.x.clamp(field.bounds.min.x, field.bounds.max.x),
            to.y.clamp(field.bounds.min.y, field.bounds.max.y),
        );
        match self.grab {
            Grab::Blank => {
                // 没超过阈值的"拖"还是单击：不许一抖就把用户的旧框顶掉
                if !self.moved && is_click(self.anchor, to) {
                    return;
                }
                self.moved = true;
                self.rect = Some(Rect::from_two_pos(self.anchor, to));
            }
            Grab::Inside => {
                if let Some(base) = self.grabbed {
                    let size = base.size();
                    // 移动不许把框推出屏外：先算整块能放得下的范围，再平移。
                    // 从原始矩形算绝对位移：夹在屏缘再拖回来，抓取点仍贴在鼠标下。
                    let min_x = field.bounds.min.x;
                    let max_x = (field.bounds.max.x - size.x).max(min_x);
                    let min_y = field.bounds.min.y;
                    let max_y = (field.bounds.max.y - size.y).max(min_y);
                    let moved = pos2(
                        (base.min.x + (to.x - self.anchor.x)).clamp(min_x, max_x),
                        (base.min.y + (to.y - self.anchor.y)).clamp(min_y, max_y),
                    );
                    self.rect = Some(Rect::from_min_size(moved, size));
                }
            }
            Grab::Handle(index) => {
                if let Some(rect) = self.rect {
                    let moved = resize(rect, index, to, aspect);
                    // 夹屏之后比例可能被削掉一角：再**只往小里**收回来（放大就又出屏了）
                    self.rect = Some(match aspect {
                        Some(r) => shrink_to_ratio(field.clamp(moved), index, r),
                        None => field.clamp(moved),
                    });
                }
            }
        }
    }

    /// 松手。三种落点：
    /// - 拖出了面积 → `Ready`（停在原地等确认，REQ-102"确认之前不落地"就靠这一格存在）；
    /// - 空白单击、没拖出面积 → 把押着的旧框还回来，回 `Ready`/`Idle`，并让调用方去看
    ///   那一扇认出的窗（[`Selection::take_window`]，REQ-108 的"单击截整窗"）；
    /// - 在已有框上单击（点把手/点框内）→ 保持原框，`Ready`。
    ///
    /// **抬起在屏外也算一次正常松手**——拖出去松手是常态，判成取消等于让用户白拖一次。
    /// `aspect`＝比例锁，同 [`Selection::drag`]：**这里最后还有一次 drag**，漏了它
    /// 就会"拖的时候守着比例、松手那一下歪掉"。
    pub fn release(&mut self, field: &Field, to: Pos2, aspect: Option<f32>) -> Stage {
        self.dragging = false;
        self.drag(field, to, aspect);
        if self.grab == Grab::Blank && !self.moved {
            self.rect = self.previous;
        }
        // 退化成一条线/一个点的矩形不是选区
        self.rect = self
            .rect
            .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0);
        self.stage = match self.rect {
            Some(_) => Stage::Ready,
            None => Stage::Idle,
        };
        self.stage
    }

    /// 抬手之后的收尾：**这一其实是单击**就返回 `true`，并把拖出来的那个退化小框丢掉、
    /// 还回按下之前手上的那份（原来没框就是没框）。
    ///
    /// 只判"空白起手势"（`Grab::Blank`）：抓把手、挪整框那些不是单击，一律原样保留。
    /// `held_sec` 是按下到抬手的时长（秒），由调用方记时——egui 0.37 没有 `press_time` 这一问，
    /// 只能自己记。两条判据任一成立就算单击：块 ≤ [`CLICK_TAP_MAX_PT`]，
    /// 或按住 ≤ [`CLICK_TAP_MAX_SEC`] 且块 ≤ [`CLICK_TAP_FLICK_PT`]。都不满足返回 `false`，什么都不动。
    pub fn settle_tap(&mut self, held_sec: f32) -> bool {
        if self.grab != Grab::Blank {
            return false;
        }
        let Some(rect) = self.rect else {
            // 手上本来就没框（没挪过的那条路 release 已经把旧值还回来了）：这就是单击
            return true;
        };
        // 两条判据任一成立就算单击（判据在 [`counts_as_single_click`]，与直选那一支同一处）
        let side = rect.width().max(rect.height());
        let tap = counts_as_single_click(held_sec, side);
        if !tap {
            return false;
        }
        self.rect = self.previous;
        self.moved = false;
        // 丢掉小框之后 stage 要跟着走（还停在 Ready 就是"状态说有一块框、几何上没有"）
        self.stage = match self.rect {
            Some(_) => Stage::Ready,
            None => Stage::Idle,
        };
        true
    }

    /// 外部（遮罩自己算好的）框直接进 `Ready`：确认时主窗用它，不再重算一遍。
    pub fn from_rect(field: &Field, rect: Rect) -> Selection {
        let mut sel = Selection::fresh();
        sel.rect = Some(field.clamp(rect));
        sel.stage = Stage::Ready;
        sel
    }

    /// 认出的那扇窗直接成为选区并确认（REQ-108 的"单击就走"）。
    pub fn take_window(&mut self, field: &Field, rect: Rect) -> Stage {
        self.rect = Some(field.clamp(rect));
        self.dragging = false;
        self.stage = Stage::Confirmed;
        self.stage
    }

    pub fn confirm(&mut self) -> Stage {
        if self.rect.is_some() {
            self.stage = Stage::Confirmed;
        }
        self.stage
    }

    /// 取消：**三个入口都汇到这里**（REQ-105），任何一条收尾都不许多做一件事。
    pub fn cancel(&mut self) {
        self.stage = Stage::Cancelled;
        self.rect = None;
        self.dragging = false;
        self.grab = Grab::Blank;
        self.grabbed = None;
    }

    /// 尺寸读数（**物理像素**的宽高，不是点）。
    ///
    /// 用户拿它判断"我框的是不是那块"，所以它必须与 [`Field::to_pixels`] 同源：
    /// 一个报点、一个裁像素，Retina 屏上就差一倍（H4 那一档本机量不到，判据先立住）。
    ///
    /// CHG-017 REQ-005 把它从"一句只读文字"改成"两个可输入的格子"之后，这里就是
    /// 那两格的**唯一真值来源**：格子的显示、提交的校验、夹取后的回填，全从这一处读。
    /// 报的是**宽高**，不是左上角——上一版写成 `px.x × px.w`，测试当场抓到：
    /// 一个 400×300 的框会念成"200 × 400"，用户照着这个数字判断自己框对了没有，就是假信息。
    pub fn size_px(&self, field: &Field) -> Option<(f32, f32)> {
        let px = self.rect.and_then(|rect| field.to_pixels(rect))?;
        Some((px.w.round().max(0.0), px.h.round().max(0.0)))
    }
}

/// 改大小：把手 `index` 跟着点走，**与它相对的那个角**钉死不动。
///
/// `aspect`＝锁定的宽高比（REQ-006，`Some(宽/高)`）。给定时：先照旧算出用户拖到的那块，
/// 再**以他拖得更狠的那根轴为准**、另一根按锁定比例反推——不是"两根都听用户的"（那样锁就没意义），
/// 也不是"永远只听宽"（拖竖边时会觉得卡住）。锚的规则与不锁时一致：
/// 角把手钉对角，边把手那根没动的轴**绕中心**长（免得框看着往一边跳）。
fn resize(rect: Rect, index: u8, to: Pos2, aspect: Option<f32>) -> Rect {
    // 只推该动的那一两条边；**拖过对边就停住**（每根动的边都拿对面那条夹一下）。
    // 让它翻面会出两种读数相同、语义相反的东西：用户想放大，结果缩小，而框看起来还是"正常的一块"。
    let (mut x0, mut y0, mut x1, mut y1) = (rect.min.x, rect.min.y, rect.max.x, rect.max.y);
    match index {
        0 => {
            x0 = to.x.min(x1);
            y0 = to.y.min(y1);
        }
        1 => y0 = to.y.min(y1),
        2 => {
            x1 = to.x.max(x0);
            y0 = to.y.min(y1);
        }
        3 => x1 = to.x.max(x0),
        4 => {
            x1 = to.x.max(x0);
            y1 = to.y.max(y0);
        }
        5 => y1 = to.y.max(y0),
        6 => {
            x0 = to.x.min(x1);
            y1 = to.y.max(y0);
        }
        _ => x0 = to.x.min(x1),
    }
    let free = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let Some(r) = aspect else {
        return free;
    };
    let (w, h) = (free.width(), free.height());
    if w <= 0.0 || h <= 0.0 {
        // 退化成一条线：不锁，也别拿 0 去除比例（除出 inf/NaN 会一路带到夹取里）
        return free;
    }
    let (nw, nh) = if w >= h * r { (w, w / r) } else { (h * r, h) };
    anchor_rect(rect, index, nw, nh)
}

/// 按把手 `index` 的**锚规则**把 `w × h` 这个尺寸落回矩形：角把手钉住对角，
/// 边把手沿自己不动的那根轴绕中心长。`resize` 的锁定分支与 `shrink_to_ratio` 共用它，
/// 两处各写一遍迟早分岔成"拖的时候钉左上、缩回来的时候钉中心"。
fn anchor_rect(rect: Rect, index: u8, w: f32, h: f32) -> Rect {
    let (mut x0, mut y0, mut x1, mut y1) = (rect.min.x, rect.min.y, rect.max.x, rect.max.y);
    let cx = (x0 + x1) / 2.0;
    let cy = (y0 + y1) / 2.0;
    match index {
        0 => {
            x0 = x1 - w;
            y0 = y1 - h;
        }
        1 => {
            x0 = cx - w / 2.0;
            x1 = cx + w / 2.0;
            y0 = y1 - h;
        }
        2 => {
            x1 = x0 + w;
            y0 = y1 - h;
        }
        3 => {
            y0 = cy - h / 2.0;
            y1 = cy + h / 2.0;
            x1 = x0 + w;
        }
        4 => {
            x1 = x0 + w;
            y1 = y0 + h;
        }
        5 => {
            x0 = cx - w / 2.0;
            x1 = cx + w / 2.0;
            y1 = y0 + h;
        }
        6 => {
            x0 = x1 - w;
            y1 = y0 + h;
        }
        _ => {
            y0 = cy - h / 2.0;
            y1 = cy + h / 2.0;
            x0 = x1 - w;
        }
    }
    Rect::from_min_max(pos2(x0.min(x1), y0.min(y1)), pos2(x0.max(x1), y0.max(y1)))
}

/// 夹过屏之后把比例**收回来**（REQ-006 的"越界夹取后比例保持"）：
/// 只往小里缩，**绝不放大**——放大就又探出屏了，那才是真正的坑。
/// 落角仍走 `anchor_rect`，与拖的时候同一套锚规则。
fn shrink_to_ratio(rect: Rect, index: u8, r: f32) -> Rect {
    let (w, h) = (rect.width(), rect.height());
    if w <= 0.0 || h <= 0.0 || r <= 0.0 {
        return rect;
    }
    let (nw, nh) = if w > h * r + 0.001 {
        (h * r, h)
    } else if h > w / r + 0.001 {
        (w, w / r)
    } else {
        return rect;
    };
    let shrunk = anchor_rect(rect, index, nw, nh);
    // 缩过头（浮点/极端比例）宁可原样，别把框弄没
    if shrunk.width() <= 0.0 || shrunk.height() <= 0.0 {
        rect
    } else {
        shrunk
    }
}

/// 锁比例时**由一根轴反推另一根**：宽高输入格与滚轮共用这一支（两处各写就会一个守比例一个不守）。
/// `by_width`＝这一帧改的是哪一格；`other`＝没被改那根的当前像素值（没锁时原样带过）。
fn locked_pair(by_width: bool, value: f32, other: f32, aspect: Option<f32>) -> (f32, f32) {
    match (by_width, aspect) {
        (_, None) => {
            if by_width {
                (value, other)
            } else {
                (other, value)
            }
        }
        (true, Some(r)) => (value, (value / r).max(1.0)),
        (false, Some(r)) => ((value * r).max(1.0), value),
    }
}

/// 锁按钮那一下：没锁 → 锁住**此刻**的实际宽高比；已锁 → 解除。
/// **不改当前框的尺寸**（REQ-006）——锁是约束之后的操作，不是"现在就把框掰成 16:9"。
fn toggle_aspect(current: Option<f32>, px: (f32, f32)) -> Option<f32> {
    match current {
        Some(_) => None,
        None if px.1 > 0.0 => Some(px.0 / px.1),
        None => None,
    }
}

// 缝 `GAP`、翻上下 `BarSide`/`side()`、药丸矩形 `rect()`、两端留白 `SIDE_PAD`、颗间缝
// `BTN_GAP` 都在 `system/bar.rs` 那一份共用件里（CHG-011 抽公共：贴图那条药丸与遮罩这条
// 读同一套几何，各写一份迟早分岔）。这里只留遮罩自己的行高 `BAR_H`、线稿槽宽 `ICON_W`
// 与下面这一处调用，线稿 `icon_button` 的画法一字不动。

/// 这一刻浮在选区边的三样各占哪一块：`(主药丸, 第二颗样式药丸, 宽高读数条)`；
/// **没有有效选区就三样都没有**。
///
/// 绘制与"按下落在哪"的判定都读这一处。两处各算一次迟早分岔——上一版正是分岔出来的：
/// 按下落在药丸上被当成"在空白处起新框"，框缩成一个点、药丸那一帧没了位置，
/// 那颗按钮再也收不到完整的按下—抬起。第二颗与读数条上线后这条更要紧：**按下落在它们上同样不许起笔**。
///
/// 宽度**按内容定**（[`bar_width`]）：全部线稿颗＋两端留白，**第一颗里没有属性下拉**
/// （用户 2026-11-23 裁定："所有的在第一个药丸中选择的属性都移除放入下方展开的第二个药丸"）。
/// 不再写死一个 300——内容只占约一半、右边空一大截黑底，正是用户那句"按钮文字排列好丑"（2026-11-11）。
/// 尺寸读数**从药丸末段挪到选区左上角**（用户 2026-11-19 两次说的那句"大小还不在左上角"），
/// 所以主药丸的宽不再计它——药丸那一块与已批准的现状一致，没有读数条时也不许多占一段。
///
/// `props` 是**这一帧该给的第二颗内容**（[`pill_props`]）：没有属性项 ⇒ 不建 Area、不计宽、
/// 翻转高度也不计它。绘制与命中判定拿同一份，两处各判一次就会出现"点了属性却起了笔"。
///
/// 翻上翻下**把两颗当一块整体**量高度（CHG-017 REQ-001）：主药丸单独放得下、加上第二颗
/// 放不下时，两颗一起翻，不许只翻一颗或让第二颗压住选区。没有第二颗时这块高度就是主药丸自己，
/// 所以选区态与其余工具的读数与现状逐字相同。读数条不参与这个判据：它锚在**左上角**，
/// 自己那一档"外侧放不下就收进框内"（[`bar::readout_rect`]）。
fn bars_of(
    sel: &Selection,
    field: &Field,
    props: &'static [Prop],
    readout_size: Option<Vec2>,
) -> Option<(Rect, Option<Rect>, Option<Rect>)> {
    let rect = sel
        .rect
        .filter(|rect| rect.width() > 0.0 && rect.height() > 0.0)?;
    let main = Vec2::new(bar_width(), BAR_H);
    let second = style_bar(props);
    let stack = match second {
        Some(size) => Vec2::new(main.x.max(size.x), main.y + GAP + size.y),
        None => main,
    };
    // 三档放置（用户 2026-11-19 对整屏那种截法定的口径）：**下方外侧 → 上方外侧 →
    // 放进选区以内**。第三档只在两边外侧都不够时出现：主药丸贴选区下缘以内，
    // 第二颗按 Above 排在它上面（"刚好翻过来，第二颗反而在工具栏药丸上面"）。
    let (main_bar, second_bar) = match bar::fits_outside(rect, stack, field.bounds) {
        Some(side) => {
            let main_bar = bar::rect(rect, main, side, field.bounds);
            (
                main_bar,
                second.map(|size| bar::style_bar_rect(main_bar, size, side, field.bounds)),
            )
        }
        None => {
            let main_bar = bar::inside_rect(rect, main, field.bounds);
            (
                main_bar,
                second.map(|size| {
                    bar::style_bar_rect(main_bar, size, bar::BarSide::Above, field.bounds)
                }),
            )
        }
    };
    // 读数条的尺寸由调用方现量好传进来（`readout_sizes`）；量不出像素时传 None ⇒
    // 整条不存在，也不许留一块看不见的命中区
    let readout = readout_size.map(|size| bar::readout_rect(rect, size, field.bounds));
    Some((main_bar, second_bar, readout))
}

/// 第二颗属性药丸的尺寸：`props` 里有几项就摆几颗下拉；**空表 ⇒ `None`**。
/// 给 `None` 同时管住两件事：不建那个 Area、翻转高度不计这一颗。
/// 有无与宽度读同一句判据（空表在 [`bar::props_width`] 那头给 0 宽），不许两处各判一次。
/// 宽度走的是**绘制那同一个迭代器**（`props.iter().map(Prop::slot_width)`）：
/// 版式画四项、算式只数三项，就是 179 那次"少一截/多一截"的形状。
fn style_bar(props: &[Prop]) -> Option<Vec2> {
    (!props.is_empty()).then(|| {
        Vec2::new(
            bar::props_width(props.iter().copied().map(Prop::slot_width)),
            BAR_H,
        )
    })
}

/// 第二颗里的一项下拉的槽宽（点）：**线样式那颗要装得下一条看得清的示例线**，
/// 大小与颜色沿用原来的 [`OPT_W`]。总宽由 [`bar::props_width`] 一处汇总。
const STYLE_OPT_W: f32 = 64.0;

/// 第二颗（属性设定）里的一项属性。**第一颗药丸不再有任何属性控件**
/// （用户 2026-11-23 裁定："所有的在第一个药丸中选择的属性都移除放入下方展开的第二个药丸，
/// 第二个药丸就是属性设定"）；这一颗给什么，由 [`pill_props`] 那张表说了算。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Prop {
    /// 线样式：示例线（与落墨同一个切段函数）
    LineStyle,
    /// 大小：数字。四件线工具是线宽、序号是圆号半径、文字是字号、
    /// 马赛克与橡皮是笔刷宽度——同一个档，各工具按自己的数组解释。
    Thickness,
    /// 颜色：色块
    Color,
}

impl Prop {
    /// 这一项的槽宽（点）：线样式要留出示例线，其余两颗同宽。
    fn slot_width(self) -> f32 {
        match self {
            Prop::LineStyle => STYLE_OPT_W,
            Prop::Thickness | Prop::Color => OPT_W,
        }
    }
}

const NO_PROPS: &[Prop] = &[];
/// 带线样式的四件：三项全给。
const LINE_PROPS: &[Prop] = &[Prop::LineStyle, Prop::Thickness, Prop::Color];
/// 序号 / 文字：吃得动大小与颜色，没有线样式可吃（`Shape::Serial`/`Text` 无 style 字段）。
const INK_PROPS: &[Prop] = &[Prop::Thickness, Prop::Color];
/// 马赛克 / 橡皮：**只有大小**。这两件的落墨里根本没有颜色的读者
/// （`Shape::Mosaic` 没有 color 字段，橡皮只是擦痕）——挂一颗颜色就是摆设，
/// 正是用户 2026-11-23 抓到的那句"橡皮擦工具还有颜色？"。
const SIZE_PROPS: &[Prop] = &[Prop::Thickness];

/// 一件工具自己的属性表。鼠标不在这里给（它自己不下笔，见 [`pill_props`]）。
fn tool_props(tool: Tool) -> &'static [Prop] {
    match tool {
        Tool::Rect | Tool::Arrow | Tool::Line | Tool::Pencil => LINE_PROPS,
        Tool::Number | Tool::Text => INK_PROPS,
        Tool::Mosaic | Tool::Eraser => SIZE_PROPS,
        Tool::Select => NO_PROPS,
    }
}

/// 鼠标**选中那一件**对象的属性表：那件有什么读者，属性面板就给什么。
fn shape_props(shape: &Shape) -> &'static [Prop] {
    match shape {
        Shape::Rect { .. } | Shape::Arrow { .. } | Shape::Line { .. } | Shape::Pencil { .. } => {
            LINE_PROPS
        }
        Shape::Serial { .. } | Shape::Text { .. } => INK_PROPS,
        Shape::Mosaic { .. } => SIZE_PROPS,
    }
}

/// 第二颗这一帧**归谁**。用户 2026-11-30 定的口径（原话"工具本身无属性，工具选择的属性
/// 在功能上是'赋予'……构建完成后，对象的属性是独立的""我选中之前那条已存在属性的对象时，
/// 属性就应该是当前对象的属性""鼠标不应该具有赋予"）——只有两条分支：
/// - **选中了一件对象** ⇒ 那颗说的是那一件自己的档（编辑已有属性），手上是哪件工具都一样；
/// - 没选中 ⇒ 那是"下一笔的赋予档"，写该工具自己那一格；**鼠标不下笔，没有赋予档**，那颗不出现。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pill {
    Object(usize),
    Assign(Tool),
}

fn pill_target(tool: Option<Tool>, selected: Option<usize>) -> Option<Pill> {
    match selected {
        Some(idx) => Some(Pill::Object(idx)),
        None => match tool {
            Some(Tool::Select) | None => None,
            Some(tool) => Some(Pill::Assign(tool)),
        },
    }
}

/// 那一颗显示哪几项：**与 [`pill_target`] 同一处判**，绘制、命中、写回读同一份。
/// 对象那件有什么读者就给什么（[`shape_props`]），赋予档照那张工具表（[`tool_props`]）。
fn pill_content(
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    target: Option<Pill>,
) -> &'static [Prop] {
    match target {
        Some(Pill::Assign(tool)) => tool_props(tool),
        Some(Pill::Object(idx)) => objects
            .lock()
            .ok()
            .and_then(|ol| ol.objects.get(idx).map(|o| shape_props(&o.shape)))
            .unwrap_or(NO_PROPS),
        None => NO_PROPS,
    }
}

/// 第二颗里的四档线样式，顺序就是显示顺序（与 `annotate::LineStyle` 同序）。
/// 画的是**示例线**（线稿走 `dash_segments`，与落墨同一个函数），不是文字——
/// 本仓有前科：拿字符当图标会显示成方块（D-5 那族）。
const LINE_STYLES: [LineStyle; 4] = [
    LineStyle::Solid,
    LineStyle::Dashed,
    LineStyle::Dotted,
    LineStyle::DashDot,
];

/// 主药丸宽 = 全部线稿颗（[`BAR_ICONS`]）+ 各项之间的 [`bar::BTN_GAP`] + 两端 [`bar::SIDE_PAD`]。
/// **不再计属性**：用户 2026-11-23 裁定属性全部搬进第二颗，第一颗只剩工具与确认三颗，
/// 于是这一支也不再收 `opts_in_bar` 那个开关（它和 [`opts_in_bar`] 一起删掉了）。
///
/// 尺寸读数**同样不计**：CHG-017 REQ-005 那一头先把它做成末段，用户 2026-11-19 两次指出
/// 位置不对（"大小还不在左上角"），现在它贴在选区左上角自成一粒浮条。
fn bar_width() -> f32 {
    let icons = BAR_ICONS.len() as f32;
    2.0 * bar::SIDE_PAD + icons * ICON_W + (icons - 1.0) * bar::BTN_GAP
}

const SIZE_SEP_W: f32 = 14.0;
/// 锁按钮那颗的槽宽（点）：与主药丸那排线稿颗同规格，看着是一"颗"而不是一块装饰。
const LOCK_SLOT_W: f32 = 26.0;
/// 那一格 `Frame` 的内边距（左右各 6）与描边（1 点，两边共 2）。
/// **这两份数同时喂两处**：`cell_w` 的加法、`size_cell` 里那颗 `Frame` 的画法——
/// 写两份迟早分岔，而分岔的形状就是"格子画宽了、字还是被切"。
const CELL_INNER_X: f32 = 6.0;
const CELL_STROKE: f32 = 1.0;
/// egui 从**外宽**里扣掉的那一截：`Frame::total_margin().sum().x`＝2×内边距＋2×描边。
/// 0.37 的 `TextEdit` 里 `desired_width` 就是外宽，文字区还要再减这一截
/// （`egui-0.37.0/src/widgets/text_edit/builder.rs:759`）。
const CELL_FRAME_X: f32 = 2.0 * CELL_INNER_X + 2.0 * CELL_STROKE;
/// 光标位（点）：打字时最后一位后面要留得出光标。
const CELL_CURSOR: f32 = 8.0;

/// 一格该多宽（**外宽**，含内边距与描边）：文字区按内容现量 ＋ 光标位 ＋ 框那一截。
///
/// 为什么不再写死 46 点：那只装得下三位数，用户 2026-11-23 拍图"px 显示框宽度不对"——
/// 四位（千位）被切掉一半，而 2× 屏上四位是常态、五位也会出现。
/// **宽度必须随内容长**：这与 165 那条"输入框跟着打出来的字长"是同一个做法。
///
/// 这一支给的是外宽，`size_cell` 那边**原样**当 `desired_width` 传：
/// 上一版在这里加过一遍框、又在那里减一遍框，文字区净少 `CELL_FRAME_X` ＝切字
/// （用户 2026-11-23 那句"还是显示不全"）。
fn cell_w(text_w: f32) -> f32 {
    text_w + CELL_CURSOR + CELL_FRAME_X
}

/// 整条读数条的宽 = 两端留白 ＋ 两格 ＋ 分隔 ＋ 锁按钮 ＋ 三条缝。
/// 颗数与缝数必须与画它那一格的版式一一对上：少一条缝就有一件掉到第二行（只有一行高）。
fn strip_w(w_cell: f32, h_cell: f32) -> f32 {
    2.0 * bar::SIDE_PAD + w_cell + h_cell + SIZE_SEP_W + LOCK_SLOT_W + 3.0 * bar::BTN_GAP
}

/// 量一段文本占多宽，用的就是**格子里那支字**（Monospace、同一个 style）。
/// 换一支字去量就会"量的窄、画的宽"，数字照样被切——与当年 `label_width` 同一道理。
fn text_w(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    ui.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE)
            .size()
            .x
    })
}

/// 算宽度时拿哪串字：**编辑中按用户打的，没编辑按当前真实像素，取更宽的那个**。
/// 取较宽者是为了拖选框时数字从三位跳到四位不会"先切一下再回正"。
/// 这只用于**算宽度**：格子里显示什么仍由 [`size_cell`] 管，这里不许改用户正在打的字。
fn width_key(typed: &str, actual_px: f32) -> String {
    let real = format!("{}", actual_px.round() as i32);
    if typed.chars().count() > real.chars().count() {
        typed.to_string()
    } else {
        real
    }
}

/// 读数条的宽度三件套：整条宽 ＋ 两格各自宽。**唯一出处**——
/// 命中判定要的那块矩形、底色矩形、格子的 desired_width 全从这里拿。
/// 分头算（尤其"条用常数、格子用现量"）就会切字，用户拍到的正是这个。
fn readout_sizes(
    ui: &egui::Ui,
    typed_w: &str,
    typed_h: &str,
    actual: (f32, f32),
) -> (f32, f32, f32) {
    let w = cell_w(text_w(ui, &width_key(typed_w, actual.0)));
    let h = cell_w(text_w(ui, &width_key(typed_h, actual.1)));
    (strip_w(w, h), w, h)
}

/// 锁按钮的**原创线稿**（REQ-006 两态）：一块锁体 ＋ 一道贝塞尔拱 ＋ 一颗钥匙孔。
///
/// 上一版是"方框加三段直线"，用户 2026-11-23 一句"锁定的按钮也好丑"——直角折线拼的
/// 锁梁看着像门框。改成贝塞尔拱（两腿垂直、顶部圆过去），锁体与那排线稿颗共用同一套
/// 居中框（一排高度才齐），中间点一颗钥匙孔。
/// 解锁态：整拱往右偏、右腿悬空三像素（"没扣上"）——靠形状区分，不靠颜色。
/// 激活底仍是 `from_white_alpha` 那一套淡白，**不许实心白**（D-48 真机拍到过
/// "选中工具纯白什么都看不到"）；也不许拿字符当图标（D-5 出过显示成方块的缺陷）。
fn lock_button(ui: &mut egui::Ui, locked: bool) -> egui::Response {
    let (id, rect) = ui.allocate_space(egui::vec2(LOCK_SLOT_W, ui.available_height()));
    let response = ui.interact(
        rect,
        id.with("ice-selection.aspect-lock"),
        egui::Sense::click(),
    );
    let ink = if response.hovered() || locked {
        egui::Color32::WHITE
    } else {
        CELL_INK
    };
    let stroke = egui::Stroke::new(1.6, ink);
    let painter = ui.painter();
    if locked || response.hovered() {
        let chip = egui::Rect::from_center_size(
            rect.center(),
            egui::vec2(rect.width() - 4.0, rect.height() - 6.0),
        );
        painter.rect_filled(
            chip,
            5.0,
            egui::Color32::from_white_alpha(if locked { 40 } else { 18 }),
        );
    }
    // 公共框：与那排线稿颗一样，所有笔画进同一个居中框
    let cbox = egui::Rect::from_center_size(rect.center(), egui::vec2(15.0, 15.0));
    let cx = cbox.center().x;
    let body =
        egui::Rect::from_min_max(pos2(cx - 6.0, cbox.min.y + 7.0), pos2(cx + 6.0, cbox.max.y));
    painter.rect_stroke(body, 2.0, stroke, egui::StrokeKind::Inside);
    painter.circle_filled(pos2(cx, body.center().y + 0.5), 1.4, ink);
    // 锁梁：贝塞尔拱。锁上＝两腿都落到锁体上沿；解锁＝整拱右移、右腿悬空
    let (left_leg, right_leg) = if locked {
        (pos2(cx - 4.0, body.min.y), pos2(cx + 4.0, body.min.y))
    } else {
        (pos2(cx - 4.5, body.min.y), pos2(cx + 5.5, body.min.y - 3.0))
    };
    let lift = body.min.y - 6.5;
    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
        [
            left_leg,
            pos2(left_leg.x, lift),
            pos2(right_leg.x, lift),
            right_leg,
        ],
        false,
        egui::Color32::TRANSPARENT,
        stroke,
    ));
    response.on_hover_text(if locked {
        "比例已锁定：拖角、输入宽高、滚轮都守这个比例（再点解除）"
    } else {
        "锁定当前框的宽高比"
    })
}

/// 一格像素输入的身份。**绘制那一格与"esc 交回焦点"两处必须从这里取**——
/// 两边各拼一次就会 esc 撤不掉焦点，下一帧它又自称还在编辑，回车就永远提交不出去。
fn size_cell_id(salt: &str, display: u8) -> Id {
    Id::NULL.with(salt).with(display)
}

/// 输入格里那串文本的校验口径：**空、非数字、≤0、大过这块屏的像素上限，一律算非法**。
/// 非法不改框，也**不许顺手夹一个值**——那会把用户打错的一个数字变成一个看不懂的框；
/// 由 [`size_cell`] 在下一帧把格内文本同步回真实尺寸（REQ-005 要的就是这个回填）。
fn parse_size_cell(text: &str, max_px: f32) -> Option<f32> {
    let value: f32 = text.trim().parse().ok()?;
    if value.is_finite() && value >= 1.0 && value <= max_px {
        Some(value.round())
    } else {
        None
    }
}

/// 浮条上那两格的墨色、底色与描边。**全部写死，不跟应用深浅色主题**。
///
/// 药丸与浮条是浮在桌面上的东西，底色从来是写死的那一份深色（见 [`BAR_BG`]，`pill.rs`
/// 里也明写"不跟应用深浅色主题走"）。上一版只套了下拉那层暗色 visuals，而 TextEdit 的
/// 字色走的是 `widgets.noninteractive.fg_stroke`——那份我没改，于是浅色主题下
/// **深底配深字**：用户 2026-11-23 拍图"像素的字完全看不到"，切到深色主题又自己出来了。
/// 那正是"跟着主题走"的症状，不是口味问题，所以这里把字色、底、描边三样都钉死。
const CELL_INK: egui::Color32 = egui::Color32::from_rgb(0xC8, 0xCA, 0xCF);
const CELL_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(48, 48, 52, 235);
const CELL_EDGE: egui::Color32 = egui::Color32::from_gray(110);

/// 一格像素输入（宽或高）。返回 `Some(像素值)` 表示**这一帧这一格提交了**
/// （提交时机＝回车或失焦，点别处/切工具都算失焦）。
///
/// 没在编辑时，格里的文本**永远等于当前真实像素**：拖把手、滚轮、认窗改了框，数字跟着走；
/// 提交的是非法值就不改框，下一帧它自己变回真实数字（调用方不需要额外的回填逻辑）。
/// 焦点状态顺手或进 `focused_out`：上面那段键位要靠它把"回车提交宽高"与"回车＝确认并钉住"分开。
/// 一格输入要的三个数，本来就同源（都来自 `readout_sizes` 与这块屏的 `Field`）：
/// 当前真实像素、可输入的上限、这一格该多宽。打包传是为了不让 `size_cell` 的参数
/// 多到看不清（clippy 也拦），顺带杜绝"调用处把两个数传串位"。
#[derive(Clone, Copy)]
struct CellSpec {
    salt: &'static str,
    actual_px: f32,
    max_px: f32,
    cell_pt: f32,
}

fn size_cell(
    ui: &mut egui::Ui,
    text: &mut String,
    spec: CellSpec,
    display: u8,
    focused_out: &mut bool,
) -> Option<f32> {
    let CellSpec {
        salt,
        actual_px,
        max_px,
        cell_pt,
    } = spec;
    // `cell_pt` 已经是**外宽**（`cell_w` 把内边距与描边都加进去了），所以这里原样交给
    // `desired_width`：egui 自己会再扣一次 `Frame::total_margin()` 才得到文字区
    // （`egui-0.37.0/src/widgets/text_edit/builder.rs:759`）。
    // 上一版在这里又减了一遍框，文字区净少 `CELL_FRAME_X`＝14 点 ⇒ 最后一位被切一半
    // （用户 2026-11-23 那句"还是显示不全"）。
    // 数字用等宽字体：位数变化时整格整格地长，不抖。
    let response = egui::TextEdit::singleline(text)
        .id(size_cell_id(salt, display))
        .desired_width(cell_pt)
        .text_color(CELL_INK)
        .font(egui::TextStyle::Monospace)
        .frame(
            egui::Frame::new()
                .fill(CELL_BG)
                .stroke(egui::Stroke::new(CELL_STROKE, CELL_EDGE))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(CELL_INNER_X as i8, 3)),
        )
        .show(ui)
        .response;
    let focused = response.has_focus();
    *focused_out |= focused;
    let committed = if focused {
        ui.input(|i| i.key_pressed(egui::Key::Enter))
    } else {
        response.lost_focus()
    };
    let parsed = if committed {
        parse_size_cell(text, max_px)
    } else {
        None
    };
    if !focused {
        *text = format!("{}", actual_px.round() as i32);
    }
    parsed
}

/// 一块矩形在**整屏光栅**里对应的 uv（0..1）。背景亮回来、悬停亮窗、标注层三处都从这里取，
/// 各写一份除法迟早分岔——而分岔出来的形状就是"亮的那块和裁出来的那块差几像素"。
fn uv_of(rect: Rect, points: Vec2, at: Vec2) -> Rect {
    // `at` = 那块屏在窗口里的起点（幕布顶上向屏外探出一截，见 `cover::TOP_OVERHANG`）。
    // 不减它 = 框里的画面比框本身高一个探出量，看到的与裁到的就不是同一张图。
    Rect::from_min_max(
        Pos2::new(
            (rect.min.x - at.x) / points.x,
            (rect.min.y - at.y) / points.y,
        ),
        Pos2::new(
            (rect.max.x - at.x) / points.x,
            (rect.max.y - at.y) / points.y,
        ),
    )
}

// 三条常量的边界钉在**编译期**：写成运行期断言会被判"常量比较恒真"而形同虚设，

// 它要的效果从来不是"跑一下看看"，是"谁改坏了就编译不过"。
/// 压暗不许等于"没压"(255)，也不许等于"看不见原图"(0)；具体档位由走查 W-6.2 定（Q-005）。
const _: () = assert!(DIM >= 60 && DIM <= 200);
/// 单击阈值必须明显小于把手命中半径，否则"点在把手上"会先被判成单击，八个把手靠内那圈就废了。
const _: () = assert!(CLICK_SLOP > 0.0 && CLICK_SLOP < HANDLE_RADIUS);
/// 单击收尾那档必须**比位移阈值宽**（不然补不上"几像素抖动"这个洞），
/// 又必须远小于"用户真想框一块"的最小尺寸——12 点比一个把手的命中半径还小。
const _: () = assert!(
    CLICK_SLOP < CLICK_TAP_MAX_PT
        && CLICK_TAP_MAX_PT < CLICK_TAP_FLICK_PT
        && CLICK_TAP_FLICK_PT <= 200.0
        && CLICK_TAP_MAX_SEC > 0.0
);
/// 八个把手 = 4 角 + 4 边。改了它，[`handle_center`] 的编号与 [`grab`] 的命中会一起分岔。
const _: () = assert!(HANDLE_COUNT == 8);
/// 药丸不许被把手压住：把手有一半探在选区外，缝至少得有那一半宽。取等号时
/// 正下方那颗把手的外缘正好贴上药丸的上缘（相接、不相叠）；要把把手画大，缝也得跟着大。
const _: () = assert!(GAP >= HANDLE_SIZE / 2.0);

// ---- 遮罩那一扇窗（egui 侧） ----

/// 遮罩能对外发出的**全部意图**。一条枚举、一处映射——与贴图那一条纪律同形：
/// 键、按钮、右键若各写一套，出的就是"点按钮有效、按键没反应"那类只对一半的缺陷。
#[derive(Debug, Clone, PartialEq)]
pub enum MaskOut {
    /// 按对勾 / 回车 / 复制 / 保存：把这扇窗自己的选区交出去确认（点=那块屏的本地点坐标）。
    /// **选区状态不再回传主窗**——上一版每帧回传，两扇子窗都在往同一格写，
    /// 结果就是"拖动一闪一闪"和"在左边拖、右边的旧框自己跳出来"（用户 2026-11-09 晚原话）。
    Confirm { display: u8, rect: Rect },
    /// 复制那颗：同样先确认，差别在落点（钉住 vs 只写剪贴板）
    ConfirmCopy { display: u8, rect: Rect },
    /// 保存那颗
    ConfirmSave { display: u8, rect: Rect },
    /// esc 或点空白：什么都不留
    Cancel,
}

/// 遮罩窗的标题。**抬层那一步按它找窗**（`system::cover`），所以这一格只许有一处定义。
pub fn mask_title(display: u8) -> String {
    format!("IceTranslator 选区 {display}")
}

/// 光标此刻落在哪块屏：返回那块屏的序号（`-D` 那个 display）。
///
/// 输入是「全局光标 + 各屏的全局矩形」，纯函数，无头可断言（副屏负偏移那条照样成立）。
/// 认窗高亮只许发生在光标真所在的那块屏上——另一扇遮罩读不到指针就退回本地 (0,0)，
/// 拿那个点去认窗会把它左上角那扇窗点亮，正是用户那句「两块屏上的窗都亮了、只有周边灰」。
///
/// 光标问不到（`None`：非 mac、无头不在主线程）或落在屏间缝隙里 → `None`，
/// 调用方退回「各遮罩沿用各自的指针判法」（与今天一致，不许因为问不到就永不认窗）。
pub fn lit_display(cursor: Option<Pos2>, screens: &[(u8, Rect)]) -> Option<u8> {
    let point = cursor?;
    screens
        .iter()
        .find(|(_, rect)| rect.contains(point))
        .map(|(display, _)| *display)
}

fn slot_key(display: u8) -> Id {
    Id::NULL.with("ice-selection.mask.slot").with(display)
}

/// 「固定」热键（F3）在遮罩还开着时递进来的"替我按下对勾"信号。
///
/// 与"选区不回传主窗"不冲突：主窗只递一个**触发**，遮窗自己手里有没有真框自己判、
/// 自己把那块矩形交出去（走的还是按对勾/回车那同一条出口）。之所以不能主窗直接替它确认：
/// 那一刻哪块屏、框在哪，只有正在拖的那一扇遮窗知道。
fn confirm_key() -> Id {
    Id::NULL.with("ice-selection.confirm-request")
}

pub fn request_confirm(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(confirm_key(), true));
}

fn confirm_requested(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(confirm_key()) == Some(true))
}

pub fn clear_confirm_request(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<bool>(confirm_key()));
}

/// 这扇遮罩自己的选区状态存在根上下文的 data 里，**按屏编号分开**。
/// 放这里而不是放 `AppState`：只有画它的那一帧会读写它，绕一圈主窗就会看到旧值（闪），
/// 而两扇窗同时写一份更会串（左屏拖动、右屏旧框跳出来）。
///
/// 格子里带一个轮号（D-42）：临时态不随遮罩关窗而清，确认那一支只把阶段推到 Confirmed、
/// 框还留在格子里，下一轮开遮罩读到的就是上一轮的框（用户 2026-11-10 原话「下次我打开
/// 还有上次的选框」）。读的时候轮号对不上就当空白，写的时候原地盖掉——与定格纹理那格
/// 同一个形状（D-41），每屏永远只有一格，不随轮数攒。
fn sel_key(display: u8) -> Id {
    Id::NULL.with("ice-selection.mask.sel").with(display)
}

/// 从那一格里读这一轮的选区。轮号对不上就是新一轮，读空白（D-42）。
/// 单独一个函数：判据直接拿真存储走一遍，不用在测试里抄一份读法。
fn load_selection(d: &egui::util::IdTypeMap, display: u8, frozen_id: u64) -> Selection {
    d.get_temp::<(u64, Selection)>(sel_key(display))
        .filter(|(old_gen, _)| *old_gen == frozen_id)
        .map(|(_, sel)| sel)
        .unwrap_or_default()
}

/// 这一轮**任一扇屏**已经拖出过框没有（REQ-108 的"用户还没有拖出选区"问的是人，
/// 不是屏）。存在根上下文、按轮号 keyed：A 屏画了框，B 屏的认窗高亮与单击截整窗
/// 都得停——不然鼠标挪到另一块屏还能点亮窗、单击还会把那一扇截走（D-45）。
/// 一轮之内只增不减：框一旦画出，到确认/esc 结束这一轮之前都算"已经有框"。
fn any_selection(root: &egui::Context, frozen_id: u64) -> bool {
    root.data(|d| {
        d.get_temp::<bool>(Id::NULL.with("ice-selection.any-sel").with(frozen_id))
            .unwrap_or(false)
    })
}

fn mark_selection(root: &egui::Context, frozen_id: u64) {
    root.data_mut(|d| d.insert_temp(Id::NULL.with("ice-selection.any-sel").with(frozen_id), true));
}

/// 这一轮**框此刻归哪块屏**（问不到 = 这一轮还没人起笔画过框）。
/// 与 [`any_selection`] 分成两格是有理由的：那一条从按下那一刻就真（要压住另一块屏的
/// 认窗高亮，D-45），这一条记的是"格子现在挂在谁名下"，起笔时就会换主人。
fn boxed_key(frozen_id: u64) -> Id {
    Id::NULL.with("ice-selection.boxed").with(frozen_id)
}

fn boxed_screen(root: &egui::Context, frozen_id: u64) -> Option<u8> {
    root.data(|d| d.get_temp::<Option<u8>>(boxed_key(frozen_id)).flatten())
}

/// 起笔时从另一块屏**押过来**的那一格（`屏号 + 选区`）。
/// 押而不删（用户 12-07 改判的时机，见 [`hand_over_box`]）：抬手若判成单击，
/// [`Selection::settle_tap`] 会把手上这一笔丢回没有，那时另一块屏刚框好的框要能复原。
fn handover_key(frozen_id: u64) -> Id {
    Id::NULL.with("ice-selection.handover").with(frozen_id)
}

/// 这块屏落定了一个框 ⇒ 把这一轮**其它屏**那一格抹掉。
///
/// 一轮只许有一个框：CHG-010 事实 10 那句"选区只在一块屏内成立"，跨屏合并不做。
/// 两块屏各留一格时用户看到的是"有两个选框"（D-58），而确认只交得出最近那一块——
/// 那个留在另一块屏上的框是他没打算要的，画着就是在说反话。
fn claim_box(root: &egui::Context, frozen_id: u64, display: u8) {
    match boxed_screen(root, frozen_id) {
        Some(prev) if prev == display => {}
        Some(other) => {
            root.data_mut(|d| {
                d.remove::<(u64, Selection)>(sel_key(other));
                d.insert_temp(boxed_key(frozen_id), Some(display));
            });
            // 被抹掉那一扇不会自己醒：指针事件只到鼠标底下这一扇，它这一帧收不到任何东西
            // （与 D-36"子窗推的意图没人取"同一个方向，只是这一次要叫醒的是**另一扇**子窗）
            wake_mask(root, other);
            // `display` 这个名字在 `tracing` 的字段语法里被占用，先在宏外头落成整数
            let screen = display;
            tracing::debug!("遮罩：{screen} 屏落定新框，{other} 屏那一格作废（一轮只留一个框）");
        }
        None => {
            root.data_mut(|d| d.insert_temp(boxed_key(frozen_id), Some(display)));
        }
    }
}

/// **起笔即顶掉**（用户 2026-12-07 对 D-58 的改判，逐字："只要在别的地方开始选框就消除之前的"）：
/// 这块屏要开始新框时，把这一轮另一块屏那一格整份押起来，屏幕上立刻只剩手上这一个框。
///
/// 同屏本来就是这个时机——[`Selection::press`] 把旧框押进 `previous`、当场换成新起点；跨屏先前
/// 挂在抬手之后，两块屏之间就多出一段"同时看见两个框"（他第一版的报法正是"新的框选完成后才消除"）。
/// 押而不删是给单击留的退路：抬手判成单击时 [`give_back_box`] 把那一格原样还回去。
fn hand_over_box(root: &egui::Context, frozen_id: u64, display: u8) {
    let Some(other) = boxed_screen(root, frozen_id).filter(|prev| *prev != display) else {
        return;
    };
    let held = root.data_mut(|d| {
        // `remove` 不吐值（egui 的 IdTypeMap 只回 `()`），先读再抹
        let held = d
            .get_temp::<(u64, Selection)>(sel_key(other))
            .filter(|(old_gen, sel)| *old_gen == frozen_id && sel.rect.is_some())
            .map(|(_, sel)| sel);
        d.remove::<(u64, Selection)>(sel_key(other));
        match held {
            Some(sel) => {
                d.insert_temp(handover_key(frozen_id), (other, sel));
            }
            None => {
                d.remove::<(u8, Selection)>(handover_key(frozen_id));
            }
        }
        d.insert_temp(boxed_key(frozen_id), Some(display));
        held
    });
    // 押走那一扇不会自己醒（指针事件只到鼠标底下这扇），不叫它画一次，旧框会赖在屏上
    wake_mask(root, other);
    // `display` 这个名字在 `tracing` 的字段语法里被占用，先在宏外头落成整数
    let screen = display;
    match held {
        Some(_) => {
            tracing::debug!("遮罩：{screen} 屏起笔，{other} 屏那一格押起来（抬手判成单击再还回去）")
        }
        None => {
            tracing::debug!("遮罩：{screen} 屏起笔，{other} 屏那一格交出来（那一格本就没有框）")
        }
    }
}

/// 手上这一笔判成单击 ⇒ 把起笔时押起来的那一格原样还回去，归属跟着换回来。
fn give_back_box(root: &egui::Context, frozen_id: u64) {
    let held = root.data_mut(|d| {
        let held = d.get_temp::<(u8, Selection)>(handover_key(frozen_id));
        d.remove::<(u8, Selection)>(handover_key(frozen_id));
        if let Some((other, sel)) = held {
            d.insert_temp(sel_key(other), (frozen_id, sel));
            d.insert_temp(boxed_key(frozen_id), Some(other));
        }
        held
    });
    if let Some((other, _)) = held {
        // 还回去那一扇也要叫醒，不然它画着还是"没有框"的样子
        wake_mask(root, other);
        let screen = other;
        tracing::debug!("遮罩：这一笔判成单击，{screen} 屏那一格还回去");
    }
}

/// 新框真落定了 ⇒ 押着的那一份不用还，丢掉。
fn drop_held_box(root: &egui::Context, frozen_id: u64) {
    root.data_mut(|d| {
        d.remove::<(u8, Selection)>(handover_key(frozen_id));
    });
}

// ---- 标注层与工具态（CHG-014） ----

fn ann_key(display: u8) -> Id {
    Id::NULL.with("ice-selection.mask.ann").with(display)
}

/// 取这一屏这一轮的标注层；轮号对不上就换一张全新的透明层（照选区那格 D-42 同形）。
///
/// **存在根上下文的 data 里**：遮罩子窗画它、主窗确认时裁它，两边读的是同一份 `Arc`。
/// 不绕帧回传——贴图那条已经验证过，状态绕主窗一圈必闪，多子窗还会串格。
/// 每屏永远只有一格：新一轮原地顶掉旧的，不随轮数攒（一层就是几十 MB）。
pub fn annotation_objects(
    ctx: &egui::Context,
    display: u8,
    frozen_id: u64,
) -> std::sync::Arc<std::sync::Mutex<ObjectList>> {
    let key = ann_key(display);
    ctx.data_mut(|d| {
        if let Some((old_gen, objects)) =
            d.get_temp::<(u64, std::sync::Arc<std::sync::Mutex<ObjectList>>)>(key)
        {
            if old_gen == frozen_id {
                return objects;
            }
        }
        let fresh = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
        d.insert_temp(key, (frozen_id, fresh.clone()));
        fresh
    })
}

/// 标注的显示纹理：**对象列表一变就重传一次**（缓存认 frozen_id + revision）。
/// 一件没画（revision 0）返回 None——不传纹理也不画，保证没动工具时与现状逐像素同。
/// 走对象引擎 `render`：逐件画几何＋对自身擦除痕迹减 alpha（H1 与旧像素同源）。
fn annotation_texture(
    child: &egui::Context,
    display: u8,
    frozen_id: u64,
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    background: &image::RgbaImage,
    hide: Option<usize>,
) -> Option<egui::TextureId> {
    let guard = objects.lock().ok()?;
    let rev = guard.revision;
    if rev == 0 {
        return None;
    }
    let key = Id::NULL.with("ice-selection.ann-tex").with(display);
    // 缓存键必须带上 hide：进入/退出再编辑时 revision 不变，只比 revision 会拿回
    // 上一张"带那件文字"的纹理，重影就消不掉（用户 2026-11-19 拍到的叠字）。
    if let Some((old_gen, old_rev, old_hide, old)) =
        child.data(|d| d.get_temp::<(u64, u64, Option<usize>, egui::TextureHandle)>(key))
    {
        if old_gen == frozen_id && old_rev == rev && old_hide == hide {
            return Some(old.id());
        }
    }
    let Ok(metrics) = FileMetrics::open() else {
        return None;
    };
    let image0 = render_excluding(&guard.objects, hide, background, &metrics);
    drop(guard);
    let (w, h) = (image0.width(), image0.height());
    let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], image0.as_raw());
    let texture = child.load_texture("ice-selection.ann", image, egui::TextureOptions::LINEAR);
    let id = texture.id();
    child.data_mut(|d| d.insert_temp(key, (frozen_id, rev, texture)));
    Some(id)
}

/// 药丸上的标注工具。一次只激活一件；再点当前这件或按 esc 回到选区态（REQ-006）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// 鼠标/选择：**唯一**能做"二次编辑"的工具——选中、整体拖、控制点改形、
    /// 选中改粗细色板、Delete 删除都只在这一件下发生（用户 2026-11-18 裁定：
    /// "再添加一个鼠标的图标，这个图标可以拖动所有的"）。排在药丸最前。
    Select,
    /// 画框
    Rect,
    /// 带箭头的线
    Arrow,
    /// 直线
    Line,
    /// 铅笔（自由绘制）
    Pencil,
    /// 序号标（单击落一个，自动加一；落在已有序号上不叠号）
    Number,
    /// 文字（单击空白唤起输入；点已写好的字＝选中，选中后再点＝就地再编辑）
    Text,
    /// 马赛克（拖区从冻结背景盒式打码）
    Mosaic,
    /// 橡皮（按像素擦痕迹）
    Eraser,
}

/// 橡皮线稿的四个角（在图标公共框里的 0..1 比例，顺时针：右上→右→左下→左）。
/// **长边必须是短边的两倍多**——四个点几乎等距就画成了菱形，那是"扁扁的一块"的来源。
/// 判据见 `the_eraser_glyph_is_a_long_block_not_a_rhombus`。
const ERASER_CORNERS: [(f32, f32); 4] = [(0.81, 0.17), (0.95, 0.48), (0.19, 0.83), (0.05, 0.52)];
/// 橡皮头那条分界线的两端（同框比例）：把靠擦痕那一小截填实。
const ERASER_HEAD: [(f32, f32); 2] = [(0.39, 0.72), (0.24, 0.41)];

/// 药丸颗 → 它激活的工具；确认三颗不是工具，返回 None。
fn tool_of(icon: BarIcon) -> Option<Tool> {
    match icon {
        BarIcon::Select => Some(Tool::Select),
        BarIcon::Rect => Some(Tool::Rect),
        BarIcon::Arrow => Some(Tool::Arrow),
        BarIcon::Line => Some(Tool::Line),
        BarIcon::Pencil => Some(Tool::Pencil),
        BarIcon::Number => Some(Tool::Number),
        BarIcon::Text => Some(Tool::Text),
        BarIcon::Mosaic => Some(Tool::Mosaic),
        BarIcon::Eraser => Some(Tool::Eraser),
        _ => None,
    }
}

/// 一件工具的样式三格（CHG-017 REQ-002）：**每工具各存一份，互不共用**——
/// 用户 2026-11-19 原话"箭头的展开是箭头的，修改箭头的不影响直线的"。
/// 默认值就是本包之前的全局默认（中档、红色、实线），所以第一次画什么都不变样。
#[derive(Clone, Copy, PartialEq)]
struct ToolStyle {
    /// 线样式（REQ-003）：只有框/箭头/直线/铅笔落墨读它
    line_style: LineStyle,
    /// 粗细档：默认中档
    thickness_idx: usize,
    /// 色板档：默认红
    color_idx: usize,
}

impl Default for ToolStyle {
    fn default() -> Self {
        Self {
            line_style: LineStyle::Solid,
            thickness_idx: 1,
            color_idx: 0,
        }
    }
}

/// 槽位数＝工具数（含鼠标那件；鼠标不读样式但占位，索引直接由工具算，省得判缺）。
const STYLE_SLOTS: usize = 9;

fn style_slot(tool: Tool) -> usize {
    match tool {
        Tool::Select => 0,
        Tool::Rect => 1,
        Tool::Arrow => 2,
        Tool::Line => 3,
        Tool::Pencil => 4,
        Tool::Number => 5,
        Tool::Text => 6,
        Tool::Mosaic => 7,
        Tool::Eraser => 8,
    }
}

/// 这件工具**允许抓取哪一类既有对象**（用户 2026-11-19 完整口径，三条都要看全）：
/// - 鼠标：什么都拖——"鼠标样式的工具能拖动所有的"；
/// - 框 / 箭头 / 直线：只拖**自己画的那一类**——"除铅笔外其他都应该是用自己的工具才能拖动"，
///   今天的报缺陷就是这句被我做没了（箭头工具选不中箭头）；
/// - 文字：**也拖自己那类**（用户 2026-11-19 晚改口："文字还是改为本身能拖动……文字工具应该
///   能选中自己的对象，双击后再次编辑"）——早先"文字归鼠标挪"那句以此为准作废；
/// - 铅笔：不拖自己的线——"铅笔自己无法拖动自己的线条"，只有鼠标拖得动；
/// - 序号 / 马赛克：**不拖自己之前的对象**（"序号、文字和马赛克是不能拖动自己之前的对象"，
///   文字那句已被上面改口覆盖，序号与马赛克仍照办），要挪都归鼠标；
/// - 橡皮：不拖，它的活是擦。
fn tool_grabs(tool: Tool, shape: &Shape) -> bool {
    match tool {
        Tool::Select => true,
        Tool::Rect => matches!(shape, Shape::Rect { .. }),
        Tool::Arrow => matches!(shape, Shape::Arrow { .. }),
        Tool::Line => matches!(shape, Shape::Line { .. }),
        Tool::Text => matches!(shape, Shape::Text { .. }),
        Tool::Pencil | Tool::Eraser | Tool::Number | Tool::Mosaic => false,
    }
}

/// 按下先试"抓这一工具管得着的那一类"：① 已选对象的**控制点**（要那件确实归本工具管）；
/// ② 命中本工具允许类型里最上面的一件（[`ObjectList::hit_matching`]——不是先取顶件再判类型，
/// 否则压在箭头上的铅笔线会挡住箭头）。抓到就 `begin_move` 压一条撤销并置好
/// `moving`/`selected`/`resize_cp`/`grab_press`，返回 true；false = 该按下去画新的。
fn try_grab_own(
    ts: &mut ToolState,
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    field: Field,
    here_pt: Pos2,
    tool: Tool,
) -> bool {
    let owns_selected = ts.selected.is_some_and(|sel| {
        objects
            .lock()
            .ok()
            .and_then(|ol| ol.objects.get(sel).map(|o| tool_grabs(tool, &o.shape)))
            .unwrap_or(false)
    });
    let cp = owns_selected.then_some(()).and_then(|()| {
        grab_control_point(
            objects,
            field,
            ts.selected.unwrap_or_default(),
            here_pt,
            CP_TOL_PT,
        )
    });
    if let Some(cp) = cp {
        if let Ok(mut ol) = objects.lock() {
            ol.begin_move();
        }
        ts.resize_cp = Some(cp);
        ts.grab_press = true;
        return true;
    }
    let hit = point_to_px(field, here_pt).and_then(|pt| {
        objects
            .lock()
            .ok()
            .and_then(|ol| ol.hit_matching(pt, 8.0, |s| tool_grabs(tool, s)))
    });
    if let Some(idx) = hit {
        if let Ok(mut ol) = objects.lock() {
            ol.begin_move();
        }
        ts.moving = Some(idx);
        ts.selected = Some(idx);
        ts.move_last = here_pt;
        ts.grab_press = true;
        return true;
    }
    false
}

/// 工具态那一扇窗自己的运行态：激活哪件 + 这一次手势的锚点与上一帧落点。
/// **与选区状态分开存**——工具手势不许碰 `next.rect`（互斥那条的一半就靠这个分离）。
/// `last` 给铅笔/橡皮用：它俩是拖到哪画到哪，每帧落上一帧到这一帧那一小段。
#[derive(Clone, PartialEq)]
struct ToolState {
    tool: Option<Tool>,
    anchor: Pos2,
    last: Pos2,
    dragging: bool,
    /// 序号标下一个要落的号：单击自增，新一轮从 1 起（某截图工具 默认同口径，
    /// 它的「从 0 开始」是可选开关）。
    next_number: u32,
    /// 文字工具开着的那条输入：落点 + 正在打的字。`None` = 没在输入。
    text_input: Option<(Pos2, String)>,
    /// **每工具一份样式**（线样式/粗细/颜色三格，REQ-002）：索引由 [`style_slot`] 算，
    /// 读写都走 [`ToolState::cur`] / [`ToolState::style_of`]，不许再出现裸的全局档索引
    /// （那是"改箭头把直线也带走了"的根）。运行态，不进 config。
    styles: [ToolStyle; STYLE_SLOTS],
    /// 铅笔/马赛克这一次拖拽累积的点（点空间）：松手建**一个** Pencil 或 Mosaic 对象
    /// （CHG-016 T-002；马赛克 2026-11-18 改涂抹式，与铅笔同走这条累积）。
    stroke_points: Vec<Pos2>,
    /// 橡皮这一次拖拽累积的轨迹点（点空间）：松手对这些点做一次 erase_pen（一条撤销）。
    erase_points: Vec<Pos2>,
    /// 正在拖动改位置的既有对象下标（CHG-016 T-005）：按下命中已有对象时置上，
    /// 拖到哪挪到哪，松手清空。`None` = 不在拖既有对象（那就是在画新的）。
    moving: Option<usize>,
    /// 拖动既有对象时上一帧的落点（点空间），用来算每帧位移。
    move_last: Pos2,
    /// 当前**选中**的既有对象下标（CHG-016 T-004/T-005）：按下命中即选中，选中态在松手后仍保留，
    /// 用于①显示它的控制点、②改粗细/颜色只作用在它身上、③Delete 删它。与 `moving` 分开：
    /// `moving` 只在拖那一两帧有值，`selected` 拖完仍在，控制点常显一档（Q-004）。
    selected: Option<usize>,
    /// 正在拖拽的控制点序号（落在 `selected` 对象的某个控制点上时置上，松手清）。
    /// `None` = 没在改形（在整体移动或在画新的）。
    resize_cp: Option<usize>,
    /// 这一按是不是"抓取既有对象"（抓角改形或整体拖动）：松手收口据此跳过"画新的"那一大段。
    /// 不能只看 `moving`/`resize_cp`——它们在松手那帧开头已被 take 走。
    grab_press: bool,
    /// 正在**二次编辑**的既有文字对象下标（文字工具：选中后再点进入）：输入确认时
    /// 就地改这一件的内容（set_text），不再新建。`None` = 这条输入是在新建。
    editing_text: Option<usize>,
    /// 鼠标工具这按落在**没有对象**的地方：整段交给选框状态机（框内拖=挪整框、
    /// 把手=调大小、空白=画新框、空白单击=旧框还回）——用户 2026-11-19 要
    /// "再按鼠标工具、框外空白处按住拖——整个选框跟着挪"。按住期间逐帧走
    /// [`Selection::drag`]，松手走 [`Selection::release`]。
    crop_moving: bool,
    /// 药丸末段那两格的**当前文本**（CHG-017 REQ-005）。没在编辑时它们等于真实像素尺寸
    /// （[`size_cell`] 每帧同步），所以打错了不改框、下一帧自己回正。运行态，不进 config。
    size_w_text: String,
    size_h_text: String,
    /// 这两格里**有没有一格正拿着键盘焦点**：上一帧的状态，给上面那段键位用的门。
    /// 没这道门就会"在宽格里按回车 = 提交宽高 ＋ 同时确认并钉住"，一按两件事。
    size_focused: bool,
    /// 比例锁（CHG-017 REQ-006）：`Some(宽/高)` = 锁住**按下那一刻**的实际比例。
    /// 只约束之后的操作（拖把手、输入宽高、滚轮），**不改当前框的尺寸**；
    /// 运行态，新一轮截图随 `ToolState::default` 回到 `None`，不进 config。
    aspect_lock: Option<f32>,
    /// 空白按下那一刻的时间戳（秒），抬手时用来算"这一是快速甩动还是真拖一块"。
    /// egui 0.37 的 `PointerState` 没有 `press_time` 可问，只能自己记；抬手即清。
    press_at: Option<f64>,
    /// 按下那一刻鼠标底下**有悬停亮着的窗**：抬手时优先选那扇窗，不卡 24pt tap 阈值。
    window_on_press: Option<Rect>,
}

/// 控制点抓取半径与画出的方块边长（点空间）：抓取比画的大一点，好按不准也抓得住。
const CP_TOL_PT: f32 = 9.0;
const CP_BOX_PT: f32 = 7.0;

/// 输入框的宽：**跟着已经打出来的字长**（用户 2026-11-19："文字框的长高应当根据输入情况变动，
/// 不该一上来就有一个超出选框的输入框"）。`widest` 是最长那一行（[`input_text_width`] 量的，
/// 只算用户敲的字，提示语不算）用**界面自己的字体**量出来的点宽，再加一条光标位
/// （**空着时不加**——空框直接落 [`MIN_INPUT_W`]，一个光标宽，用户 2026-12-03 口径）。
///
/// 上限仍夹在"从起点到那块屏的右缘"——这条不是为了把框撑满屏，而是为了**不许自动折行**
/// （CHG-018 的硬口径：控件自己折了就会出现"看到两行、落下去一行"）。给到刚好够写字，
/// 既贴内容也不会折：折行只会发生在比屏还宽的行上，那种行本来就只能到屏边为止。
fn input_width(widest: f32, at_x: f32, bounds: Rect) -> f32 {
    let want = if widest > 0.0 {
        widest + CURSOR_SLACK
    } else {
        MIN_INPUT_W
    };
    let room = (bounds.max.x - at_x - 8.0).max(MIN_INPUT_W);
    want.clamp(MIN_INPUT_W, room)
}

/// 编辑框该多宽：只量用户敲的那几行（逐行用界面字体量，取最宽），**提示语不算**——
/// 用户 2026-12-03 口径"一个光标宽的大小，随输入变化而变化"：空框不许被一句提示撑开。
/// 没有字（或全是空行）返回 0.0，宽度落回 [`MIN_INPUT_W`] 那个光标宽的小框。
fn input_text_width(
    text: &str,
    font: &egui::FontId,
    fonts: &mut egui::epaint::text::FontsView<'_>,
) -> f32 {
    text_lines(text)
        .iter()
        .map(|line| {
            fonts
                .layout_no_wrap(line.to_string(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0f32, f32::max)
}

/// 光标位（点）：字后面的留白，**观感参数**，不是几何约束。
const CURSOR_SLACK: f32 = 24.0;
/// 空框的最小宽度（点）：一个光标（约 2pt）＋外框左右内边距各 8——用户 2026-12-03
/// 口径"一个光标宽的大小"：空框靠外圈那 1px 描边看得见，不许被下限撑成一大条。
const MIN_INPUT_W: f32 = 18.0;

/// 文字编辑器自己排版：行高锁成标注层那条 `字号 × LINE_HEIGHT_RATIO`——egui 默认按字体上下伸部算
/// （20pt 只有 21），多行时编辑框里比落墨每行紧 4pt。字色字号也在这里给，TextEdit 只管光标与输入。
/// （缺陷 D-55，2026-12-03 真机"双击旧件，整片文字往右下突出"的那一半。）
fn edit_layout_job(
    text: &str,
    font: egui::FontId,
    ink: egui::Color32,
    wrap_width: f32,
) -> egui::text::LayoutJob {
    let line_h = font.size * LINE_HEIGHT_RATIO;
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, ink, wrap_width);
    job.sections[0].format.line_height = Some(line_h);
    job
}

/// 编辑框 Area 该落在哪，才能让**第一行的墨迹左上**正好压在 `pp`（对象的 at，或新建时的点击点）。
/// 不写死常数：拿排好的 galley 自己量——首行首字基线减 ascent 就是墨迹顶，加上外框内边距(8,4)与
/// 首行 pos 再反推。空文本（一个字都没有）就拿"一"排一次当探针，三种字号同一公式。
/// （缺陷 D-55 的另一半：Area 直接放 at 会把首行墨迹右推 8、下推 4.8。）
fn editor_origin(pp: egui::Pos2, galley: &egui::Galley, margin: egui::Vec2) -> egui::Pos2 {
    // 首行没字形（文本以回车开头）时顺延到第一个有字的行，把它多走的那几行 pos.y
    // 折算回首行——两行格式相同，墨迹的行内偏移一样，只差行位置的整数倍。
    let first_row_y = galley.rows.first().map_or(0.0, |placed| placed.pos.y);
    let Some(g) = galley
        .rows
        .iter()
        .find_map(|placed| placed.row.glyphs.first())
    else {
        // 整篇没字形：调用方空文本时拿"一"的探针进来，走不到这；真到了也只能原样落
        return pp;
    };
    // 墨迹左上 = Area 落点 + 内边距 + 首行 pos + (g.pos.x, g.pos.y − font_ascent)；
    // 要它等于 pp，反推落点。
    let ink_offset = egui::vec2(g.pos.x, first_row_y + g.pos.y - g.font_ascent);
    pp - margin - ink_offset
}

/// 编辑框 y 的上限夹取（REQ-002 不许跑出屏，原 `input_pos` 保留的那半截行为）：预计高度 =
/// 行数 × 字号 × 1.25 + 内边距，装不下就把**整块往上挪**——只挪位置，不改字号、不吞行数
/// （用户敲出来的行不能消失）。
fn clamp_editor_y(at_y: f32, est_h: f32, bounds: Rect) -> f32 {
    if at_y + est_h > bounds.max.y {
        (bounds.max.y - est_h).max(bounds.min.y)
    } else {
        at_y
    }
}

/// 编辑框的外框：透明底、一圈 1 点淡描边、内边距 (8,4)、圆角 6。描边与内边距**只在这里给一次**；
/// 落点反推、文字区宽、可用宽要的那截内缩，都从它自己报的 `total_margin()` 取（内边距＋描边，
/// egui `Frame` 的口径）——以前三处各写一个 8/4，描边那 1 点谁也没算，再编辑时字就偏 1 点。
fn editor_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(egui::Color32::TRANSPARENT)
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_white_alpha(70)))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .corner_radius(egui::CornerRadius::same(6))
}

/// 画文字编辑框，回它的外框（「按下落在框外＝确认这条输入」拿它判）。
/// **生产与无头测试共用这一支**：宽、落点、排版只在这里定一次——两处各写一份，
/// 测试验的就不是真机上跑的那段。
fn draw_text_editor(
    ui: &egui::Ui,
    id: Id,
    at: Pos2,
    text: &mut String,
    font: egui::FontId,
    ink: egui::Color32,
    bounds: Rect,
) -> Rect {
    let frame = editor_frame();
    // 内容相对外框**左上角**的内缩（内边距＋描边，各一边）。下面的宽度与落点都读这一份；
    // 要两边之和时乘 2，不用 `sum()`——那个给的就是左右之和，拿它当单边会把落点多推一倍。
    let inset = frame.total_margin().left_top();
    // 行数与字号先算好（REQ-002：随行数长高、不许跑出屏、不许压药丸）。
    let rows = text_lines(text).len();
    // 宽跟着内容：只量用户敲的那几行（`input_text_width`，提示语不算——用户
    // 2026-11-19"不该一上来就有一个超出选框的输入框"；2026-12-03 又点名
    // "一个光标宽的大小，随输入变化而变化"，空框不许被一句提示撑开）。
    // 量的是控件真正会用的那个 font_id，不是字号×字符数——估小了会误折行，估大了就是当初那个毛病。
    // `wide` 是**文字区**的宽：控件自己那层 Frame 是 NONE，不另扣。
    let widest = ui.fonts_mut(|f| input_text_width(text, &font, f));
    let wide = input_width(widest, at.x, bounds);
    // 探针（D-55）：与控件同一支排版、同一个排版宽，把内容排一遍，落点从它反推。
    // 空文本拿"一"当探针，三档字号同一公式、不写死常数。
    let probe = ui.fonts_mut(|f| {
        f.layout_job(edit_layout_job(
            if text.is_empty() {
                "一"
            } else {
                text.as_str()
            },
            font.clone(),
            ink,
            wide,
        ))
    });
    // 落点由排好的 galley 反推（缺陷 D-55，2026-12-03 真机"双击旧件，整片文字往右下
    // 突出"）：Area 直接放 at 会把首行墨迹右推、下推一截内缩，再编辑时字挪位。
    // 反推完第一行的墨迹左上正好压回 at。
    let mut pt = editor_origin(at, &probe, inset);
    // 装不下就整块往上挪（REQ-002，原 input_pos 那半截行为原样保留）：
    // 只挪 y，不改字号、不吞行数；预计高＝行数 × 字号 × LINE_HEIGHT_RATIO ＋ 上下内缩。
    // 夹的必须是**反推之后**的落点：225 那版夹的是 at.y 再拿去当落点，等于把刚减掉的
    // 内边距与字位偏移原样加回去（横向修好了，纵向还偏着）。
    let est_h = (rows.max(1) as f32) * font.size * LINE_HEIGHT_RATIO + inset.y * 2.0;
    pt.y = clamp_editor_y(pt.y, est_h, bounds);
    let area = egui::Area::new(id)
        .fixed_pos(pt)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            // 可用宽由**这一帧的内容**给，不继承 Area 自己上一帧的宽。egui 的 Area 拿上一帧的
            // 矩形当这一帧的 max_rect（containers/area.rs），而控件的宽是
            // min(想要的宽, 可用宽)——两下合起来成了"框只窄不宽"的死循环：空框改成 18 点之后，
            // 每敲一个字都只拿得到上一帧那一丁点宽，于是"一个字一行、一直向下"
            //（用户 2026-12-04 真机）。
            ui.set_max_width(wide + inset.x * 2.0);
            frame.show(ui, |ui| {
                // 多行控件（CHG-018 REQ-002）：回车由 TextEdit 自己插换行，
                // 高度随行数自然长；宽度＝上面量出来的内容宽，**给够当前这一行就
                // 不会自动折**——落墨只认用户敲的回车。
                // 行高/字位由我们自己的 layouter 排（edit_layout_job，D-55）：
                // TextEdit 默认那套行高按字体上下伸部算，与落墨不是一条。
                let mut layouter = |ui: &egui::Ui,
                                    buffer: &dyn egui::widgets::text_edit::TextBuffer,
                                    _wrap_width: f32| {
                    // 敲键那一帧控件递进来的宽度还是**敲之前**那份，按它排 28pt 的汉字
                    // 当场折一行、下一帧才回来；所以排版宽按此刻缓冲区里的内容自己量，
                    // 与上面同一个函数，不另立口径。
                    let widest = ui.fonts_mut(|f| input_text_width(buffer.as_str(), &font, f));
                    let wrap = input_width(widest, at.x, bounds);
                    ui.fonts_mut(|f| {
                        f.layout_job(edit_layout_job(buffer.as_str(), font.clone(), ink, wrap))
                    })
                };
                let edit = egui::TextEdit::multiline(text)
                    .id(id.with("edit"))
                    .frame(egui::Frame::NONE)
                    // 打出来的字用**所选的颜色与字号**（不是默认灰黑前景），
                    // 与落下去的那件文字同一格样式⇒所见即所得。
                    .text_color(ink)
                    .font(font.clone())
                    .desired_width(wide)
                    .layouter(&mut layouter)
                    .show(ui);
                if !edit.response.has_focus() {
                    edit.response.request_focus();
                }
            });
        });
    area.response.rect
}

/// 以**选框中心为固定点**把框改成 `w_px × h_px`（物理像素）。
///
/// 用户 2026-11-19 两条都指到这一支：滚轮扩缩"就以选框中心为固定点扩大，不接受别的点位"，
/// 而 T-004 那两个宽高输入格说的是同一件事——**两条路共用这一个函数**，各写一份迟早分岔成
/// "输入格算的中心不是滚轮那个中心"。
///
/// 换算只经 [`Field::to_pixels`] / [`px_to_point`] 这一条漏斗（CHG-009 事实 22 立的规矩）；
/// 探出屏外就夹，夹完返回的是**实际能给到的那块**，调用方拿它回写读数——不许显示一个尺寸、
/// 给的是另一个。屏比例不可信（`to_pixels` 给 None）时原样还，不猜。
fn resize_keep_center(rect: Rect, w_px: f32, h_px: f32, field: Field) -> Rect {
    let Some(px) = field.to_pixels(rect) else {
        return rect;
    };
    let (cx, cy) = (px.x + px.w / 2.0, px.y + px.h / 2.0);
    let (Some(min), Some(max)) = (
        px_to_point(field, (cx - w_px / 2.0, cy - h_px / 2.0)),
        px_to_point(field, (cx + w_px / 2.0, cy + h_px / 2.0)),
    ) else {
        return rect;
    };
    field.clamp(Rect::from_min_max(min, max))
}

/// 滚轮一格的方向：**物理向上＝+1（放大）**，与系统"自然滚动"开关无关。
/// AppKit 的 `delta.y` 已经按系统滚动方向换算过一次：关着自然滚动时向上滚为正、开着为负，
/// 所以这里按 `natural` 把符号统一回"物理向上"，别再猜第二次。
fn wheel_notches(delta_y: f32, natural: bool) -> f32 {
    let raw = if natural { -delta_y } else { delta_y };
    if raw != 0.0 { raw.signum() } else { 0.0 }
}

/// 滚轮一格给多大：**宽高各 1 像素**（用户 2026-11-19 第二次口径——上一版按 6% 扩缩他嫌快，
/// 点名要"横纵都是一个像素点一个像素点放大"）。`notches` 是这一帧数到的格数，正＝放大。
/// 固定点是中心，这件事由 [`resize_keep_center`] 管，这里只管"这一格长几个像素"。
/// 下限 [`MIN_CROP_PX`]：再小框就成一个点了，宁可停住。
const MIN_CROP_PX: f32 = 20.0;

fn wheel_step_px((w, h): (f32, f32), notches: f32) -> (f32, f32) {
    (
        (w + notches).max(MIN_CROP_PX),
        (h + notches).max(MIN_CROP_PX),
    )
}

impl ToolState {
    /// 当前激活工具那一格样式；没激活工具给默认（选区态的读数/预览不许因此崩）。
    fn cur(&self) -> ToolStyle {
        self.tool
            .map(|t| self.styles[style_slot(t)])
            .unwrap_or_default()
    }

    /// 指名要某一工具的槽（控件写回用：工具在那儿是已知的，不靠"当前"这个模糊概念）。
    fn style_of(&mut self, tool: Tool) -> &mut ToolStyle {
        &mut self.styles[style_slot(tool)]
    }
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            tool: None,
            anchor: Pos2::ZERO,
            last: Pos2::ZERO,
            dragging: false,
            next_number: 1,
            text_input: None,
            styles: [ToolStyle::default(); STYLE_SLOTS],
            stroke_points: Vec::new(),
            erase_points: Vec::new(),
            moving: None,
            move_last: Pos2::ZERO,
            selected: None,
            resize_cp: None,
            grab_press: false,
            editing_text: None,
            crop_moving: false,
            // 两格先给空串：第一帧没焦点就会立刻被同步成真实像素尺寸（不会出现"空框在闪"）
            size_w_text: String::new(),
            size_h_text: String::new(),
            size_focused: false,
            aspect_lock: None,
            press_at: None,
            window_on_press: None,
        }
    }
}

fn tool_key(display: u8) -> Id {
    Id::NULL.with("ice-selection.mask.tool").with(display)
}

fn load_tool_state(d: &egui::util::IdTypeMap, display: u8, frozen_id: u64) -> ToolState {
    d.get_temp::<(u64, ToolState)>(tool_key(display))
        .filter(|(old_gen, _)| *old_gen == frozen_id)
        .map(|(_, ts)| ts)
        .unwrap_or_default()
}

/// 工具手势的点 → 物理像素。**与裁剪同一条换算**（[`Field::to_pixels`]）：
/// 119 那版直线/箭头/铅笔/橡皮把点坐标直接喂给物理像素的层函数，1.0× 屏上看不出、
/// 2× 屏上会差一倍——八件工具的手势全收进这一个漏斗，不许再旁路。
fn point_to_px(field: Field, p: Pos2) -> Option<(f32, f32)> {
    let r = field.to_pixels(Rect::from_min_size(p, Vec2::ZERO))?;
    Some((r.x, r.y))
}

/// 物理像素点 → 点空间（[`point_to_px`] 的逆）：控制点、选中框存的是像素，画到 egui 要换算回来。
/// `scale` 不可信（零宽屏）时返回 `None`，与正着走同一条护栏。
fn px_to_point(field: Field, p: (f32, f32)) -> Option<Pos2> {
    let scale = field.scale()?;
    Some(pos2(
        field.bounds.min.x + p.0 / scale,
        field.bounds.min.y + p.1 / scale,
    ))
}

/// 那一下是否落在**八个把手**上（点空间，容差沿用状态机自己那一套 [`HANDLE_RADIUS`]）。
///
/// 两处各写一个数就会出现"看着能抓、实际抓不到"；这里不复用 `Selection::press` 的返回值，
/// 是因为 `press` 有副作用：落在空白处它会把旧框押进 `previous` 并换成一个零尺寸的点——
/// 只想"先问一句是不是把手"的时候不许把框弄没（这正是药丸那一段踩过的同一形状）。
fn on_crop_handle(rect: Rect, here: Pos2) -> bool {
    (0..HANDLE_COUNT).any(|handle| here.distance(handle_center(rect, handle)) <= HANDLE_RADIUS)
}

/// 控制点只在"离它 ≤ `tol_pt` 且离对象落墨盒中心 > `tol_pt`"时才抢（缺陷 D-56，2026-12-03 真机
/// "太小的时候不能直接拖动"）：小对象四个角的抓取圈会把整个本体盖住，一按就成改形——
/// 离中心近说明这一下按在本体中段，归整体拖动；长线两端离中心远，照旧能改形。
fn grab_control_point(
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    field: Field,
    sel: usize,
    here_pt: Pos2,
    tol_pt: f32,
) -> Option<usize> {
    let (cps, center_px) = objects.lock().ok()?.objects.get(sel).map(|o| {
        let (x0, y0, x1, y1) = o.ink_box();
        let center = Rect::from_min_max(pos2(x0, y0), pos2(x1, y1)).center();
        (o.control_points(), (center.x, center.y))
    })?;
    let center_pt = px_to_point(field, center_px)?;
    cps.into_iter().enumerate().find_map(|(i, cp)| {
        px_to_point(field, cp)
            .filter(|pp| pp.distance(here_pt) <= tol_pt && here_pt.distance(center_pt) > tol_pt)
            .map(|_| i)
    })
}

/// 改选中对象样式（REQ-006/T-005 ＋ CHG-017 REQ-001）：文字取字号档、其余取线宽档，
/// 马赛克不改（只吃背景）。线样式**只在手上这一格有它的控件时才给**（[`restyle_line_style`]），
/// 给不给都由调用方决定，这里不替它猜。
/// 换算成物理像素后交给 `ObjectList::restyle`（内部压一条撤销快照，一次改＝一条撤销）。
fn restyle_selected(
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    field: Field,
    sel: usize,
    thickness_idx: usize,
    color_idx: usize,
    line_style: Option<LineStyle>,
) {
    let Some(scale) = field.scale() else { return };
    let Ok(mut ol) = objects.lock() else { return };
    if sel >= ol.objects.len() {
        return;
    }
    // 先定这一档数值该喂哪个数组：**与落墨那一处同一张表**——文字是字号、序号是圆号半径、
    // 其余是线宽。上一版把序号也算成线宽（`THICKNESS` 最大 7 点），选中序号改大小就会
    // 把 14 点的号压成 7 点，看着像"改了但改错了"。
    let width = match ol.objects[sel].shape {
        Shape::Text { .. } => TEXT_SIZE[thickness_idx],
        Shape::Serial { .. } => BADGE_RADIUS[thickness_idx],
        _ => THICKNESS[thickness_idx],
    } * scale;
    // 样式入参：T-001 那阵子这里恒给 None（点粗细/颜色不许顺手改线样式）。
    // T-003 上线后由 [`restyle_line_style`] 决定给不给：给就是 Some(当前工具那一格)。
    ol.restyle(sel, width, PALETTE[color_idx], line_style);
}

/// 选中态改样式时，**线样式这一项只在"这一帧第二颗真有它"才下发**。
///
/// 判据是 [`pill_props`] 那张表，不是"工具是哪一件"：序号/文字/马赛克/橡皮现在也展开
/// 第二颗了，可它们那几项里没有线样式——要是拿它们格子里的默认实线去 restyle，
/// 箭头刚设好的虚线就会被悄悄压回实线（用户看不见的原因）。
fn restyle_line_style(shows_line_style: bool, style: LineStyle) -> Option<LineStyle> {
    shows_line_style.then_some(style)
}

/// 档表里离这个数值最近的一档（选中态要把对象存的物理像素折回档位）。
fn nearest_index(table: &[f32], value: f32) -> usize {
    let mut best = 0usize;
    let mut best_gap = f32::MAX;
    for (i, v) in table.iter().enumerate() {
        let gap = (v - value).abs();
        if gap < best_gap {
            best = i;
            best_gap = gap;
        }
    }
    best
}

/// 读这一件对象**自己**的档（用户 2026-11-30 那句"构建完成后，对象的属性是独立的"）。
/// 宽度存的是物理像素，按这一屏的 scale 折回档位，**折法与 [`restyle_selected`] 喂数值那张表
/// 同一张**（文字字号／序号圆号半径／其余线宽）——两处各折迟早分岔成"显示中档、落墨粗档"。
/// 拿不到 scale 或值不在任何档上就退回默认档：宁可显示默认，也不许显示一个不存在的档。
fn object_style(shape: &Shape, scale: f32) -> ToolStyle {
    let (value, color, line_style) = match shape {
        Shape::Rect {
            width,
            color,
            style,
            ..
        }
        | Shape::Arrow {
            width,
            color,
            style,
            ..
        }
        | Shape::Line {
            width,
            color,
            style,
            ..
        }
        | Shape::Pencil {
            width,
            color,
            style,
            ..
        } => (*width, Some(*color), Some(*style)),
        Shape::Serial { radius, color, .. } => (*radius, Some(*color), None),
        Shape::Text {
            font_size, color, ..
        } => (*font_size, Some(*color), None),
        Shape::Mosaic { width, .. } => (*width, None, None),
    };
    let table: &[f32] = match shape {
        Shape::Text { .. } => TEXT_SIZE.as_slice(),
        Shape::Serial { .. } => BADGE_RADIUS.as_slice(),
        _ => THICKNESS.as_slice(),
    };
    let mut style = ToolStyle::default();
    if scale > 0.0 {
        style.thickness_idx = nearest_index(table, value / scale);
    }
    if let Some(rgb) = color {
        style.color_idx = PALETTE.iter().position(|c| *c == rgb).unwrap_or_default();
    }
    if let Some(s) = line_style {
        style.line_style = s;
    }
    style
}

/// 序号标落一件：点换像素 → 建 Serial 对象（号取画面上现存最大号 +1，一件没有则从 1 起，
/// 见 `ObjectList::serial_frontier`；撤销/删掉某颗不留断号）。
fn stamp_number(
    ts: &ToolState,
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    field: Field,
    at: Pos2,
) {
    let Some(scale) = field.scale() else { return };
    let Some(center) = point_to_px(field, at) else {
        return;
    };
    if let Ok(mut ol) = objects.lock() {
        ol.push_serial(
            center,
            BADGE_RADIUS[ts.cur().thickness_idx] * scale,
            PALETTE[ts.cur().color_idx],
        );
    }
}

/// 把开着的那条文字输入落成 Text 对象：取走 → 空白不落 → 点换像素 → 存文本与字号。
/// 字体读不出只 warn（NFR-3）。
/// **二次编辑走另一条**：`editing_text` 有值＝这条输入是在改一件已存在的文字——
/// 就地 set_text（位置/字号/颜色都不动，一次＝一条撤销），不新建。
fn commit_text_input(
    ts: &mut ToolState,
    objects: &std::sync::Arc<std::sync::Mutex<ObjectList>>,
    field: Field,
) {
    let Some((at, text)) = ts.text_input.take() else {
        return;
    };
    let text = text.trim();
    let editing = ts.editing_text.take();
    if let Some(idx) = editing {
        // 编辑已有件：改成空白＝当作删除这条输入的内容没有意义，保留原样只关输入。
        if !text.is_empty() {
            if let Ok(mut ol) = objects.lock() {
                ol.set_text(idx, text.to_string());
            }
        }
        return;
    }
    if text.is_empty() {
        return;
    }
    let Some(scale) = field.scale() else { return };
    let Some(p) = point_to_px(field, at) else {
        return;
    };
    if FileMetrics::open().is_err() {
        tracing::warn!("文字标注：本机字体读不出，这一条没落");
        return;
    }
    let owned = text.to_string();
    if let Ok(mut ol) = objects.lock() {
        ol.push(AnnoObject {
            shape: Shape::Text {
                at: p,
                text: owned,
                font_size: TEXT_SIZE[ts.cur().thickness_idx] * scale,
                color: PALETTE[ts.cur().color_idx],
            },
            erased: Vec::new(),
        });
    }
}

/// ⌘C 的**复制事件载体**（界面层转译出的 `Event::Copy`，CHG-024 v0.2 REQ-502）过不过这道门：
/// 手里真有框、宽高格没拿焦点、文字输入框没开着——开着就让给输入框（TextEdit 自己吃复制，
/// 规格明写 SHALL NOT 被抢）。手里没框也不许替用户猜一块全屏当"这张图"。
/// 按键事件那支（⌘C 以按键出现的平台）的门仍在原分支里，两支同一出口。
fn copy_ready(ts: &ToolState, has_rect: bool) -> bool {
    !ts.size_focused && ts.text_input.is_none() && has_rect
}

fn viewport_of(display: u8) -> egui::ViewportId {
    egui::ViewportId::from_hash_of(Id::NULL.with("ice-selection.mask").with(display))
}

/// 叫醒某一扇遮罩重画。光标跨屏时「认窗高亮的那扇」要换人，而子窗不会自己醒
/// （指针事件只到鼠标底下那一扇，另一扇收不到任何事件），得由主窗点名让它重画一次。
pub fn wake_mask(ctx: &egui::Context, display: u8) {
    ctx.request_repaint_of(viewport_of(display));
}

/// 取走这一扇遮罩攒下的意图（帧循环每帧一次）。
pub fn take_outs(ctx: &egui::Context, display: u8) -> Vec<MaskOut> {
    let key = slot_key(display);
    let slot = ctx.data_mut(|d| {
        d.get_temp::<std::sync::Arc<std::sync::Mutex<Vec<MaskOut>>>>(key)
            .unwrap_or_else(|| {
                let fresh = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                d.insert_temp(key, fresh.clone());
                fresh
            })
    });
    slot.lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default()
}

fn slot_of(ctx: &egui::Context, display: u8) -> std::sync::Arc<std::sync::Mutex<Vec<MaskOut>>> {
    let key = slot_key(display);
    ctx.data_mut(|d| {
        d.get_temp::<std::sync::Arc<std::sync::Mutex<Vec<MaskOut>>>>(key)
            .unwrap_or_else(|| {
                let fresh = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                d.insert_temp(key, fresh.clone());
                fresh
            })
    })
}

/// 一扇遮罩这一帧要画的东西。
pub struct MaskScreen {
    /// `-D` 的序号，用来命名窗口与配对
    pub display: u8,
    /// 那块屏的点尺寸
    pub points: Vec2,
    /// 那块屏的**物理像素**尺寸（= 冻结帧的真实尺寸）。标注层按它建，
    /// 手势的点坐标经 `Field::to_pixels` 换进来——与裁剪同一条换算，Retina 上不会差一倍。
    pub px: Vec2,
    /// 那块屏的全局左上角（与系统窗口表同一坐标系）。认窗靠它把全局矩形换回本地。
    pub origin: Pos2,
    /// 认窗那一份快照（整段遮罩期间不变，见 `system::windows::Snapshot`）
    pub windows: std::sync::Arc<crate::system::windows::Snapshot>,
    /// 冻结帧的纹理（**由根上下文加载**，与贴图那一条同一个做法）
    pub texture: egui::TextureId,
    /// 这一轮冻结的轮号。选区那格带着它存取：轮号一换就当空白（D-42）
    pub frozen_id: u64,
    /// 光标此刻是不是真在这块屏上（由帧循环问窗口服务器算出，见 [`lit_display`]）。
    /// **认窗高亮只在这块屏上做**：另一扇遮罩读不到指针会退回本地 (0,0)，拿那个点认窗
    /// 会把它左上角那扇窗点亮（用户那句「两块屏上的窗都亮了」）。问不到光标时帧循环给
    /// `true`，退回各窗自己的指针判法（与今天一致）。压暗那一档不受它影响。
    pub cursor_here: bool,
    /// 冻结帧原图（物理像素）。马赛克从它取色打码——与遮罩画的是同一份 `Arc`。
    pub frame: std::sync::Arc<image::RgbaImage>,
}

/// 画一扇遮罩。每帧对该 show 的每块屏各调一次（CHG-009 事实 25 那条：deferred viewport 是每帧 show）。
///
/// 压暗 = **整屏一张冻结图乘一个暗档**，选区那块再按原亮度重画一遍。
/// 这里刻意不用透明窗口、不用鼠标穿透：那两个属性正是 D-29 那次吞掉全部点击与键盘的元凶，
/// 而乘暗这一条路在探针里逐点核对过（红 `(220,30,30)` → `(99,13,13)`）。
pub fn show(ctx: &egui::Context, screen: &MaskScreen) {
    // `-D` 的序号。闭包要 `'static`，所以一进来就按值带走
    let display = screen.display;
    let viewport = viewport_of(display);
    let builder = egui::ViewportBuilder::default()
        .with_title(mask_title(display))
        .with_decorations(false)
        // 透明底是为了根除按 F1 那一瞬白屏（用户 2026-11-13 真机复报）。deferred 子视口拿不到
        // eframe 只给根窗那层"建窗先藏、第一帧画完再露"的防白闪（wgpu_integration 的 create_window），
        // 而不透明窗的默认原生底是白——窗先露、第一帧 wgpu 还没把冻结图盖上那一小段就是白。改成
        // 透明底，那一小段透出的是桌面（冻结图本就是桌面快照，几乎一样）；第一帧把冻结图不透明铺满
        // 整屏（下方 painter.image），稳态仍是整屏不透明。"先藏再露"这条路走不通：eframe 对不可见的
        // deferred 视口直接不跑 UI 闭包（wgpu_integration「Nothing will be shown」），藏了就永远画不出第一帧。
        .with_transparent(true)
        .with_has_shadow(false)
        // 这一档只是**下限**：真盖住 Dock 与菜单栏靠 `system::cover` 那一次原生抬层，
        // 头几帧幂等重下、收敛即收手。留着它是为了让抬层失败时退回"至少还置顶在普通窗之上"。
        .with_always_on_top()
        .with_position(egui::pos2(0.0, 0.0))
        .with_resizable(false)
        // 窗口尺寸 = 那块屏 + 顶上探出的一截。**与 `cover::cover_display` 请求的是同一块大窗**：
        // 两边不一致时框架每帧会按自己的 viewport 值把这扇窗摆回去，抬层就永远收敛不了。
        .with_inner_size(egui::vec2(
            screen.points.x,
            screen.points.y + crate::system::cover::TOP_OVERHANG,
        ));

    let texture = screen.texture;
    let points = screen.points;
    let px = screen.px;
    let origin = screen.origin;
    // 幕布在屏顶之外还探出一截（`cover::cover_display` 请求的就是那一截大的窗）。
    // 于是屏的内容在窗口里整体下移这么多点：窗口坐标要还原成屏幕坐标，处处减这个 `pad`。
    // 常数是同一个，两侧不许各写数字（`the_field_insets_by_the_same_overhang` 钉住）。
    let pad = egui::vec2(0.0, crate::system::cover::TOP_OVERHANG);
    let frozen_id = screen.frozen_id;
    let cursor_here = screen.cursor_here;
    let windows = screen.windows.clone();
    let frame = screen.frame.clone();
    // 闭包要 'static：把这一帧要用的几个数**按值**带走，不带引用

    let root = ctx.clone();
    let slot = slot_of(ctx, display);

    ctx.show_viewport_deferred(viewport, builder, move |ui, _class| {
        // N0 读数：这一扇遮罩**真的画上第一帧**的时刻——白屏的终点就是这一行。
        // 按轮号作废，一轮一块屏只记一次；只读缓存，不参与任何判定。
        let paint_key = Id::NULL.with("ice-selection.first-paint").with(display);
        if ui.ctx().data(|d| d.get_temp::<u64>(paint_key)) != Some(frozen_id) {
            // `display` 这个名字在 `tracing` 的字段语法里被占用，先在宏外头落成整数
            let screen = display;
            tracing::debug!(
                screen,
                t_ms = crate::system::probe::now_ms(),
                "遮罩：第一帧已画"
            );
            ui.ctx().data_mut(|d| d.insert_temp(paint_key, frozen_id));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Resizable(false));
            // 这一格跑在 AppKit `drawRect` 内：不碰系统状态。菜单栏不归这里管——
            // 遮罩靠自身层级压过菜单弹层（`cover::cover_level`，D-54 定案）。
        }
        let child = ui.ctx().clone();
        // 那块屏在**窗口内**的矩形：顶上探出的那一截不属于任何屏，所以原点内缩 `pad`。
        // 下游一切换算（裁剪 `to_pixels`、标注 `point_to_px`、药丸摆放、认窗）都以 `bounds.min`
        // 为准，内缩这一处就全对；漏了就是"看到的与拿到的差一截"。
        let field = Field::new(Rect::from_min_size(pad.to_pos2(), points), points);
        // 这一扇窗自己的选区：**读写都在这一帧里完成**，不绕主窗一圈。
        // 轮号对不上就是新一轮截图，读空白（D-42：上一轮的框不许跟过来）
        let mut next = ui.ctx().data(|d| load_selection(d, display, frozen_id));
        let mut changed = false;
        // 标注层与工具态：都按 (屏, 轮号) 存取，与选区那格同形（D-42：新一轮读空白）。
        // 层从根上下文取——确认时主窗拿的是同一份 Arc，不绕帧回传。
        let ann_field = Field::new(Rect::from_min_size(pad.to_pos2(), points), px);
        let objects = annotation_objects(&root, display, frozen_id);
        let mut ts = ui.ctx().data(|d| load_tool_state(d, display, frozen_id));
        let tool_before = ts.clone();
        // 指针读回来是**窗口坐标**，减掉探出那一截才是屏幕坐标。没指针时仍退回屏幕左上角
        // （与内缩前同一个值，各屏的"读不到指针"判法不变）。
        let here = ui
            .input(|i| i.pointer.interact_pos())
            .map_or(Pos2::ZERO, |p| p - pad);
        let holding = ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary));
        // 认窗（REQ-108）：**光标真在这块屏、这一轮还没框、也没在拖**的时候，鼠标底下那扇应用窗亮出来。
        // 已经有框就不再认——那会儿用户在调自己那个框，亮另一扇窗只会跟他抢注意力。
        // "还没框"问的是**这一轮所有屏**（any_selection）：A 屏画了框，B 屏也不许再认（D-45）。
        // `cursor_here` 把另一块屏挡在外面：那扇遮罩读不到指针，`here` 会是本地 (0,0)，
        // 不挡的话它左上角那扇窗会被点亮（用户那句「两块屏上的窗都亮了、只有周边灰」）。
        let hover = if cursor_here
            && next.rect.is_none()
            && !any_selection(&root, frozen_id)
            && !holding
            && ts.tool.is_none()
        {
            windows.candidate(origin, here, field.bounds)
        } else {
            None
        };
        // 压暗铺在**屏那一块**，顶上探出的一截不画：它在屏外，画了也只是让 uv 多算一截空边
        let full = field.bounds;
        // 整屏压暗
        ui.painter().image(
            texture,
            full,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            egui::Color32::from_rgb(DIM, DIM, DIM),
        );
        // 认出的那扇窗：按原亮度亮出来 + 一圈强调色边。**不画把手**——它不是给用户调的，
        // 单击就整扇拿下（画了把手反而像在说"你可以拖它"）。
        if let (None, Some(rect)) = (next.rect, hover) {
            let uv = uv_of(rect, points, pad);
            ui.painter().image(texture, rect, uv, egui::Color32::WHITE);
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(2.0, HOVER_EDGE),
                egui::StrokeKind::Inside,
            );
        }
        // 选区那块按原亮度 + 白边 + 八个把手
        if let Some(rect) = next.rect {
            let uv = uv_of(rect, points, pad);
            ui.painter().image(texture, rect, uv, egui::Color32::WHITE);
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, egui::Color32::WHITE),
                egui::StrokeKind::Outside,
            );
            for handle in 0..HANDLE_COUNT {
                let center = handle_center(rect, handle);
                ui.painter().rect_filled(
                    Rect::from_center_size(center, Vec2::splat(HANDLE_SIZE)),
                    0.0,
                    egui::Color32::WHITE,
                );
            }
        }

        // 标注层盖在压暗与选区之上：笔迹是用户画的内容，不被暗档乘色。
        // 空层不传纹理也不画——没动工具时这一扇与现状逐像素同（REQ-001）。
        // hide=正在二次编辑的那件文字：它的内容已经显示在输入框里，渲染层再画一遍
        // 就是用户拍的"对象里再开一层对象、字叠字"（重影）。
        //
        // **按选区裁**（用户 2026-11-19 抓到）：箭头画到选区外、再把选框缩小，框外那一截在
        // 遮罩里照旧显示，可钉住之后的成品里只剩框内那一截——看到的不等于拿到的。
        // 光栅是整屏的，对象本体一个不删：只画选区那块 uv，所以选框再放大，那一截又回来。
        // 没选区时不画这一层（那种时刻框都没谈得上"框外"）。
        if let Some(tex) = annotation_texture(
            &child,
            display,
            frozen_id,
            &objects,
            &frame,
            ts.editing_text,
        ) {
            if let Some(rect) = next.rect {
                ui.painter()
                    .image(tex, rect, uv_of(rect, points, pad), egui::Color32::WHITE);
            }
        }

        // 键盘：esc 取消、回车确认、command+c／ctrl+c 复制这一张。收不收得到取决于应用是否前台——
        // 那一步在 `cover::focus`，头几帧重下、收敛即收手（实测激活要一两帧才落地，"发一次就当成功"是错的）。
        // **三个键都先过状态机再交意图**：esc 要把这一扇窗自己的框清掉，状态各窗自持，
        // 主窗不会替它清，留着它下一次开遮罩就带着上一次的框。
        let mut esc_closed_size = false;
        let mut keys: Vec<MaskOut> = child.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    } => {
                        // esc 五层由近及远：先收**宽高输入格**（不改框，也不退工具、不关遮罩）、
                        // 再收文字输入（不落字，esc 是取消键）、
                        // 再**取消选中**（有控制点/选中框先收起它，工具不退）、
                        // 再退工具（REQ-006，框还在）、选区态才是取消遮罩。
                        if ts.size_focused {
                            // 焦点表在 Context 那边，这个闭包里动不了——记一笔到闭包外去交回。
                            ts.size_focused = false;
                            esc_closed_size = true;
                            None
                        } else if ts.text_input.is_some() {
                            ts.text_input = None;
                            ts.editing_text = None;
                            None
                        } else if ts.selected.is_some() {
                            ts.selected = None;
                            ts.resize_cp = None;
                            None
                        } else if ts.tool.is_some() {
                            ts.tool = None;
                            ts.dragging = false;
                            None
                        } else {
                            next.cancel();
                            Some(MaskOut::Cancel)
                        }
                    }
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        ..
                    } => {
                        // 输入开着：回车 = **换行**，不再落字（用户 2026-11-19 裁定
                        // "回车换行，失焦时落字"）。这里什么都不做，让下面那个多行
                        // TextEdit 自己吃掉回车插一个 `\n`——我们若在这一格把它消费掉，
                        // 换行就永远进不了缓冲。落字交给三条失焦路径（点框外 / 切工具 /
                        // 对勾·复制·保存出口前）。
                        //
                        // 宽高那一格拿着焦点时同样什么都不做：这里的回车由 [`size_cell`] 消费成
                        // "提交宽高"。少了这一条，在宽格里按一次回车会**既改框又确认钉住**，
                        // 一按两件事（用户最不能忍的那种）。
                        if ts.text_input.is_some() || ts.size_focused {
                            None
                        } else {
                            next.confirm();
                            next.rect.map(|rect| MaskOut::Confirm { display, rect })
                        }
                    }
                    // **command+c（mac）/ ctrl+c（其他）= 药丸上那颗「复制」按了一下**（某截图工具 同款，
                    // 用户 2026-11-11 第 5 条）。只在**手里真有框**时兑现：没框就什么都不做，
                    // 不许替用户猜一块全屏当"这张图"复制出去。
                    egui::Event::Key {
                        key: egui::Key::C,
                        pressed: true,
                        modifiers,
                        ..
                    } if (modifiers.command || modifiers.ctrl)
                        && !modifiers.alt
                        && !modifiers.shift
                        && !ts.size_focused
                        && next.rect.is_some() =>
                    {
                        // 复制的是落完字的成品：开着的输入先落层
                        commit_text_input(&mut ts, &objects, ann_field);
                        next.rect.map(|rect| MaskOut::ConfirmCopy { display, rect })
                    }
                    // **界面层转译出来的复制事件**（CHG-024 v0.2 REQ-502）：⌘C 在 macOS 上
                    // 以 `Event::Copy` 出现、不再以按键事件入列，上一支等不到它——同一出口
                    // 在这里接住。文字输入框开着时**不动**（让给输入框），宽高格拿着焦点同理，
                    // 门与判据都收在 [`copy_ready`] 一处。
                    egui::Event::Copy if copy_ready(&ts, next.rect.is_some()) => {
                        // 门保证没有开着的输入，无需落字，直接同一出口
                        next.rect.map(|rect| MaskOut::ConfirmCopy { display, rect })
                    }
                    _ => None,
                })
                .collect()
        });
        // esc 收了宽高那一格：焦点表在 Context 那边，闭包里动不了，只能在闭包外把它交回去。
        // 不交回去，那一格下帧仍自称 focused，于是回车永远只提交宽高、永远退不出来。
        if esc_closed_size {
            ui.ctx().memory_mut(|m| {
                m.surrender_focus(size_cell_id("ice-selection.size-w", display));
                m.surrender_focus(size_cell_id("ice-selection.size-h", display));
            });
        }
        // 「固定」热键（F3）按下来的那一帧：手里真有框的这一扇遮窗替用户按下对勾。
        // 并进上面同一个 `keys`，走同一条推意图的出口——不新开 queue.push / wake_root 的点。
        // 没框就留着这个请求（下一次有框再兑现），主窗那侧在新轮开始时清掉，不跨轮误触。
        if confirm_requested(&child) && next.rect.is_some() {
            clear_confirm_request(&child);
            commit_text_input(&mut ts, &objects, ann_field);
            next.confirm();
            if let Some(rect) = next.rect {
                keys.push(MaskOut::Confirm { display, rect });
            }
        }
        if !keys.is_empty() {
            changed = true;
            if let Ok(mut queue) = slot.lock() {
                queue.extend(keys);
            }
            wake_root(&root);
        }
        // 撤销（CHG-015 REQ-001）：command+z / ctrl+z 撤最近一笔标注。只动层 + 叫醒自己，
        // **不推意图**——撤销不是遮罩的收/发，主窗不该被打扰。文字输入开着时让给输入框
        // （TextEdit 自己吃 cmd+z）；repeat 滤掉长按连发，一下只撤一笔。
        let undo_pressed = child.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Z,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if (modifiers.command || modifiers.ctrl)
                        && !modifiers.alt
                        && !modifiers.shift
                )
            })
        });
        // 重做（CHG-016 REQ-003 / Q-003）：command+shift+z 或 ctrl+y 补回最近撤掉的一笔。
        let redo_pressed = child.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Z,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if (modifiers.command || modifiers.ctrl) && modifiers.shift
                ) || matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Y,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if modifiers.ctrl && !modifiers.shift
                )
            })
        });
        // 删除键（REQ-007）：Delete／退格删掉当前**选中**的那件对象（一次＝一条撤销）。
        // 只清对象 + 叫醒自己，不推意图（与撤销同口径）。文字输入开着时让给输入框删字。
        let delete_pressed = child.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: k,
                        pressed: true,
                        modifiers,
                        ..
                    } if (k == &egui::Key::Delete || k == &egui::Key::Backspace)
                        && modifiers.is_none()
                )
            })
        });
        if ts.text_input.is_none() {
            if undo_pressed {
                if let Ok(mut ol) = objects.lock() {
                    if ol.undo() {
                        // 撤销可能删掉/换回对象，选中下标会指错，一律清空
                        ts.selected = None;
                        ts.resize_cp = None;
                        child.request_repaint();
                    }
                }
            } else if redo_pressed {
                if let Ok(mut ol) = objects.lock() {
                    if ol.redo() {
                        ts.selected = None;
                        ts.resize_cp = None;
                        child.request_repaint();
                    }
                }
            } else if delete_pressed {
                // 越界（选中后又被别处删掉）时 remove 返回 false，什么都不动
                let hit = ts.selected;
                if let (Some(idx), Ok(mut ol)) = (hit, objects.lock()) {
                    if ol.remove(idx) {
                        ts.selected = None;
                        ts.resize_cp = None;
                        child.request_repaint();
                    }
                }
            }
        }

        // 文字输入框：**先画再派发手势**——「按下落在框外 = 确认这条输入」要先知道框在哪。
        // esc 在上面已经处理（收输入不落字）；**回车不在这里拦**，留给 TextEdit 插换行
        // （CHG-018 REQ-001：回车换行、失焦才落字）。
        // 打字时的字色/字号先取出来（用户 2026-11-19："输入的时候文字颜色是灰黑色，文字本身
        // 不应该透明，应该是和下面选择颜色大小一样的格式"）——**必须在下面 as_mut() 可变借用
        // 之前读**，否则借用打架；也必须是**文字工具自己那一格**，不是全局默认。
        let input_style = ts.cur();
        let input_ink = egui::Color32::from_rgba_unmultiplied(
            PALETTE[input_style.color_idx][0],
            PALETTE[input_style.color_idx][1],
            PALETTE[input_style.color_idx][2],
            255,
        );
        let input_font = egui::FontId::proportional(TEXT_SIZE[input_style.thickness_idx]);
        let mut input_rect = None;
        if let Some((at, text)) = ts.text_input.as_mut() {
            let id = Id::NULL.with("ice-selection.text-input").with(display);
            input_rect = Some(draw_text_editor(
                ui,
                id,
                *at,
                text,
                input_font.clone(),
                input_ink,
                ann_field.bounds,
            ));
        }

        // 鼠标：按下落在哪 → 拖动 → 抬起。**状态就在这一扇窗自己身上读写**，
        // 不经过主窗一圈（上一版经过，于是"拖了没框"、"一闪一闪"、"左屏拖右屏跳框"）
        //
        // **落在药丸上的那一下不算框选手势。** 先前没有这一条：按下落在对勾上，`press` 先把
        // 旧框换成一个零尺寸的点，药丸那一块下一帧就没了位置，那颗按钮收不到完整的
        // "按下—抬起"——真机上的表现就是"点了对勾什么都不钉"（用户 2026-11-09 晚第二条原话）。
        // 命中判定与绘制必须拿到同一个宽度：两处各自现量就会一个宽一个窄（切字的另一种）
        // 第二颗的内容同样**只在这里定一次**：绘制与命中读同一份 `props`。
        // 若让绘制那头的 `ts.selected` 自己再判一遍，"刚选中、这一帧第二颗才长出来"
        // 就会让按下落在药丸将来的位置上、却被当成画布起笔。
        let pill = pill_target(ts.tool, ts.selected);
        let props = pill_content(&objects, pill);
        let strip_now = next
            .size_px(&field)
            .map(|px| readout_sizes(ui, &ts.size_w_text, &ts.size_h_text, px).0);
        let bars_now = bars_of(&next, &field, props, strip_now.map(|w| Vec2::new(w, BAR_H)));
        let on_bar = bars_now.is_some_and(|(bar, style, readout)| {
            bar.contains(here)
                || style.is_some_and(|second| second.contains(here))
                || readout.is_some_and(|ro| ro.contains(here))
        });
        let pressed = ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
        let released = ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary));
        // D-54 取证：按下那一刻遮罩窗与系统的原生读数（层级/框/键盘窗/前台/实际生效的表现选项）。
        // 2026-12-04 真机"三样选项都生效、应用在前台，苹果菜单照样从角上弹出来"，两支合成点击
        // 探针都复现不出，只能让真应用在按下那一刻自己报数。
        if pressed {
            if let Some(state) = crate::system::cover::window_state(&mask_title(display)) {
                tracing::debug!("遮罩：按下时的原生读数 here={here:?} {state}");
            }
        }
        if ts.tool.is_none() {
            // 选区态：既有手势逐字不变（REQ-006 的"默认与现状一致"就靠这一支原样保留）
            if pressed && !on_bar {
                ts.window_on_press = if next.rect.is_none() && !any_selection(&root, frozen_id) {
                    let c = windows.candidate(origin, here, field.bounds);
                    if c.is_none() {
                        tracing::debug!(
                            "遮罩：按下认空 origin={origin:?} here={here:?} bounds={:?} entries={}",
                            field.bounds,
                            windows.entries.len(),
                        );
                    }
                    c
                } else {
                    None
                };
                // 起笔即顶掉（D-58 改判的时机，用户 12-07 逐字："只要在别的地方开始选框就消除之前的"）：
                // 只在"这块屏手上本来没有框"时押——手上有框时这一按是拖角或挪整框，属同一块屏的
                // 延续动作，不该把另一块屏那一格卷进来。真正落定仍在抬手，那时押着的那份才丢。
                if next.rect.is_none() {
                    hand_over_box(&root, frozen_id, display);
                }
                next.press(&field, here, HANDLE_RADIUS);
                // 记下按下时刻：抬手时要拿它算"这一是不是快速甩动"（见 CLICK_TAP_MAX_SEC）
                ts.press_at = Some(ui.input(|i| i.time));
                changed = true;
            } else if ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
                let before = next.rect;
                next.drag(&field, here, ts.aspect_lock);
                changed = next.rect != before;
            }
            // 抬起只在"真的拖过"之后交给状态机：没进 Dragging 的抬起（药丸上那一下）不许去动框，
            // 它会把 `previous` 那份旧值当结果还回来。
            if released && next.dragging {
                next.release(&field, here, ts.aspect_lock);
                // 空白单击 = 要鼠标底下那扇窗（REQ-108，用户原话"单击就相当于对整个应用界面
                // 一样的大小进行了截图"）。**认不出来就什么都不做**：`release` 已经把押着的旧框
                // 还回来了，不许顺手清掉它，也不许猜一个全屏框交出去。
                //
                // "手上还有没有框"这一条**只能在 release 之后问**：按下与抬起通常落在不同帧，
                // 按下那一帧已经把旧框押进 `previous`、把 `rect` 换成了一个零尺寸的点，
                // 在抬起那一帧的开头去看 `rect` 只会看到那个点——真机读数就是"单击认窗从不触发"。
                // `release` 之后 `rect` 恰好等于 gesture 之前的那份值，问它才是问对了东西。
                // 抬手先问一句"这一其实是单击吗"（几像素抖动的快速单击会拖出一个退化小框，
                // 只看位移的 `clicked()` 认不出它——用户 2026-11-23 那次"瞬间松开没选到窗"就是它）。
                // 是单击就把那个小框丢掉、还回按下之前的那份，再去认窗。
                // 没记到按下时刻（比如抬起落在别的帧）就当"慢"，只走尺寸那条判据，不猜
                let held = ui.input(|i| i.time) - ts.press_at.unwrap_or(f64::MAX / 4.0);
                let held = if held.is_finite() && held < 60.0 {
                    held
                } else {
                    999.0
                };
                ts.press_at = None;
                let saved_window = ts.window_on_press.take();
                // `release` 已经跑过：手上下真拖出过一块，`rect` 就是那块（没拖则等于 `previous`）。
                // 这一问必须排在直选判定之前——只看按住多久会把一次利落的框选吞成整窗（D-59）。
                let box_side = next.rect.map_or(0.0, |r| r.width().max(r.height()));
                let window_click =
                    saved_window.is_some_and(|wr| window_take_on_release(held as f32, box_side, here, wr));
                if let Some(wr) = saved_window.filter(|_| !window_click) {
                    tracing::debug!(
                        "遮罩：window_click=false 按住={held:.3}秒 块={box_side:.1}点 here={here:?} wr={wr:?}"
                    );
                }
                if window_click {
                    next.rect = next.previous;
                    next.moved = false;
                    next.stage = match next.rect {
                        Some(_) => Stage::Ready,
                        None => Stage::Idle,
                    };
                    if let Some(rect) = saved_window {
                        next.take_window(&field, rect);
                        tracing::info!(
                            "遮罩：按下时亮窗抬手直选 {rect:?} 按住={held:.3}秒 块={box_side:.1}点"
                        );
                        if let Ok(mut queue) = slot.lock() {
                            queue.push(MaskOut::Confirm { display, rect });
                        }
                        wake_root(&root);
                    }
                } else {
                    let tap = next.settle_tap(held as f32);
                    // 框真落定了才算这一轮归这块屏（D-58），押起来的那一份随之丢掉；
                    // 判成单击或没拖出框 ⇒ 把起笔时押掉的那格原样还回去（他 12-07 要的是
                    // "起笔即消除"，但一次手抖不该连带吃掉另一块屏刚框好的框）。
                    if !tap && next.rect.is_some() {
                        claim_box(&root, frozen_id, display);
                        drop_held_box(&root, frozen_id);
                    } else {
                        give_back_box(&root, frozen_id);
                    }
                    tracing::debug!(
                        "遮罩：抬手 块={box_side:.1}点 按住={held:.3}秒 → {}",
                        if tap {
                            "单击（去认窗）"
                        } else {
                            "框选"
                        }
                    );
                    if tap && next.rect.is_none() && !any_selection(&root, frozen_id) {
                        if let Some(rect) = windows.candidate(origin, here, field.bounds) {
                            next.take_window(&field, rect);
                            tracing::info!("遮罩：单击认窗，整扇拿下 {rect:?}");
                            if let Ok(mut queue) = slot.lock() {
                                queue.push(MaskOut::Confirm { display, rect });
                            }
                            wake_root(&root);
                        }
                    }
                }
                changed = true;
            }
        } else {
            // 工具态：手势只动画笔，**不碰 next.rect**（互斥的另一半）。八件工具松手/单击
            // 建一个对象推进 ObjectList（CHG-016 T-002，取代旧"直接落像素"）。按下先命中测试：
            // 点落在已有对象上就抓起来拖（T-005 移动，一次拖动＝一条撤销），落在空白才画新的。
            // 只改对象列表 + 叫醒自己，不推意图、不叫主窗。
            let clamp_pt = |p: Pos2| {
                pos2(
                    p.x.clamp(ann_field.bounds.min.x, ann_field.bounds.max.x),
                    p.y.clamp(ann_field.bounds.min.y, ann_field.bounds.max.y),
                )
            };
            // 落在药丸 / 下拉弹出菜单 / 文字输入框这些浮层上的那一下不算画手势：
            // `is_pointer_over_egui` 认出指针正压在某个 Foreground 浮层上（画布是 Background
            // 根面板，不在此列）。少了这一条，从色板下拉里选个颜色会在菜单底下的画布上
            // 顺手点出一笔（REQ-003 换档换色不许污染画面）。
            //
            // 八个把手那一圈**先于起笔**（用户 2026-11-19："所有无论什么工具，都能够改变选框
            // 大小"——选箭头拉把手时拉不动、画出去一支箭头）。把手是画在选区边上的、
            // 与手上是什么工具无关，所以抓住它的优先级也不分工具。
            let on_handle = next.rect.is_some_and(|rect| on_crop_handle(rect, here));
            if pressed && !on_bar && !ui.ctx().is_pointer_over_egui() {
                if let Some(rect) = input_rect {
                    // 输入开着：落在框外那一下 = 确认这条输入，这一下不起新手势；
                    // 落在框里交给 TextEdit（挪光标），不动工具态。
                    if !rect.contains(here) {
                        commit_text_input(&mut ts, &objects, ann_field);
                    }
                } else if on_handle {
                    // 这一整段交回选框那台已被真机验证的状态机，走的门与鼠标工具那段
                    // **同一扇**（`crop_moving`）：拖逐帧走 `drag`、松手走 `release`，不新造一套。
                    next.press(&field, here, HANDLE_RADIUS);
                    ts.crop_moving = true;
                    ts.dragging = true;
                    changed = true;
                } else {
                    // 工具归类（用户 2026-11-18 裁定，"我说了没问题的不要动"之外的唯一改判）：
                    // **抓取/拖动/控制点/改样式/删除只归鼠标工具**——各绘制工具按下永远画新的，
                    // 不再命中抓取既有对象（此前"箭头工具能拖方框"的归类错就在旧的命中测试）。
                    // 两段共用的"起笔"收进 begin_stroke：Select 点空白与绘制工具按下走同一条。
                    let begin_stroke = |ts: &mut ToolState| {
                        ts.selected = None;
                        ts.resize_cp = None;
                        ts.anchor = clamp_pt(here);
                        ts.last = ts.anchor;
                        match ts.tool {
                            Some(Tool::Pencil | Tool::Mosaic) => ts.stroke_points = vec![ts.anchor],
                            Some(Tool::Eraser) => ts.erase_points = vec![ts.anchor],
                            _ => {}
                        }
                    };
                    match ts.tool {
                        Some(Tool::Select) => {
                            // 鼠标工具三段：①②抓对象（它管所有类型，含铅笔线）——控制点改形
                            // 或整体拖动，都先 begin_move 压一条撤销；③ 没有对象的地方整段交回
                            // 选框状态机（挪整框/调把手/画新框），空白单击由 release 把旧框原样
                            // 还回（不触发认窗——那是选区态的事）。
                            if !try_grab_own(
                                &mut ts,
                                &objects,
                                ann_field,
                                clamp_pt(here),
                                Tool::Select,
                            ) {
                                ts.selected = None;
                                ts.resize_cp = None;
                                // ③ 这一按归选框状态机管（用户 2026-11-19 点名要的效果）
                                next.press(&field, here, HANDLE_RADIUS);
                                ts.crop_moving = true;
                                changed = true;
                            }
                            ts.dragging = true;
                        }
                        Some(tool @ (Tool::Rect | Tool::Arrow | Tool::Line)) => {
                            // 这三件**先试抓自己那一类**（用户 2026-11-19："除铅笔外其他都应该是
                            // 用自己的工具才能拖动"——箭头工具该能选中箭头），抓不到才画新的。
                            // 抓到的那一件同时可拖、可改角、可改样式、可 Delete（都读 selected）。
                            if !try_grab_own(&mut ts, &objects, ann_field, clamp_pt(here), tool) {
                                begin_stroke(&mut ts);
                            }
                            ts.dragging = true;
                        }
                        Some(Tool::Pencil) | Some(Tool::Eraser) | Some(Tool::Mosaic) => {
                            // 这三件按下**永远只起笔**：铅笔线只有鼠标拖得动（用户原话），
                            // 马赛克按今天口径也不拖自己之前的块（要挪归鼠标），
                            // 橡皮的活是擦、不许抓。
                            begin_stroke(&mut ts);
                            ts.dragging = true;
                        }
                        Some(Tool::Number) => {
                            // 序号工具只管落新号：**命中已有序号就什么都不做**——既不叠下一个号
                            // （用户 2026-11-18："序号标放在已有的序号上无法创建下一个序号"），
                            // 也不拖它（用户 2026-11-19："序号、文字和马赛克是不能拖动自己之前的对象"，
                            // 序号要挪归鼠标）。
                            ts.selected = None;
                            ts.resize_cp = None;
                            let on_serial =
                                point_to_px(ann_field, clamp_pt(here)).is_some_and(|pt| {
                                    objects.lock().is_ok_and(|ol| {
                                        ol.hit_matching(pt, 8.0, |s| {
                                            matches!(s, Shape::Serial { .. })
                                        })
                                        .is_some()
                                    })
                                });
                            if !on_serial {
                                stamp_number(&ts, &objects, ann_field, clamp_pt(here));
                            }
                        }
                        Some(Tool::Text) => {
                            // 上一条还没确认的先落
                            commit_text_input(&mut ts, &objects, ann_field);
                            // 三段（用户 2026-11-18："文本工具点击原来的，点一下是选中对象，
                            // 选中后再点就是编辑"）：① 命中**已选中**的文字件 → 就地再编辑；
                            // ② 命中未选中的文字件 → 选中；③ 其余 → 在这一点开新建输入。
                            let hit = point_to_px(ann_field, clamp_pt(here)).and_then(|pt| {
                                objects.lock().ok().and_then(|ol| {
                                    ol.hit_matching(pt, 8.0, |s| tool_grabs(Tool::Text, s))
                                })
                            });
                            let text_idx = hit;
                            match text_idx {
                                Some(i) if ts.selected == Some(i) => {
                                    let edited = objects.lock().ok().and_then(|ol| {
                                        let Shape::Text {
                                            at,
                                            text,
                                            font_size,
                                            color,
                                        } = &ol.objects.get(i)?.shape
                                        else {
                                            return None;
                                        };
                                        // 编辑时粗细/颜色下拉改的就是这一件（REQ-006 选中改样式）：
                                        // 把这件的字号/颜色反查回档位索引，让下拉显示当前档
                                        ts.style_of(Tool::Text).thickness_idx = TEXT_SIZE
                                            .iter()
                                            .position(|&t| {
                                                (t * ann_field.scale().unwrap_or(1.0) - font_size)
                                                    .abs()
                                                    < 0.5
                                            })
                                            .unwrap_or(ts.cur().thickness_idx);
                                        ts.style_of(Tool::Text).color_idx = PALETTE
                                            .iter()
                                            .position(|&c| c == *color)
                                            .unwrap_or(ts.cur().color_idx);
                                        Some((*at, text.clone()))
                                    });
                                    if let Some((at_px, current)) = edited {
                                        if let Some(pp) = px_to_point(ann_field, at_px) {
                                            ts.selected = Some(i);
                                            ts.editing_text = Some(i);
                                            ts.text_input = Some((pp, current));
                                            child.request_repaint();
                                        }
                                    }
                                }
                                Some(i) => {
                                    // 未选中的文字：**抓起来**（可拖、可改样式、可 Delete）——
                                    // 用户 2026-11-19 晚改口"文字还是改为本身能拖动，文字工具
                                    // 应该能选中自己的对象"。抓住后松开=选中；已选中再点一下
                                    // 才进编辑（上面那一格）。
                                    if let Ok(mut ol) = objects.lock() {
                                        ol.begin_move();
                                    }
                                    ts.moving = Some(i);
                                    ts.selected = Some(i);
                                    ts.move_last = clamp_pt(here);
                                    ts.grab_press = true;
                                    ts.dragging = true;
                                }
                                None => {
                                    ts.selected = None;
                                    ts.resize_cp = None;
                                    ts.text_input = Some((clamp_pt(here), String::new()));
                                }
                            }
                        }
                        _ => {
                            // 纯绘制件（框/箭头/直线/铅笔/马赛克/橡皮）：按下**永远只起笔**，
                            // 命中抓取已归鼠标工具——橡皮那一下也因此不再误拖对象。
                            begin_stroke(&mut ts);
                            ts.dragging = true;
                        }
                    }
                }
            }
            // 拖拽中：抓着的控制点→逐帧改形（T-004）；抓着的既有对象→逐帧平移；铅笔/橡皮→累积点。
            if ts.dragging && ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
                let to = clamp_pt(here);
                if ts.crop_moving {
                    // 鼠标工具抓着选框：挪框/调大小逐帧走选区那台已被真机验证的状态机
                    next.drag(&field, to, ts.aspect_lock);
                    changed = true;
                } else if let (Some(sel), Some(cp)) = (ts.selected, ts.resize_cp) {
                    // 改形：手上那点换成物理像素，把 selected 对象的第 cp 个控制点拖过去
                    // （begin_move 已在按下那帧压过快照，这里逐帧改不再压）。
                    if let Some(p) = point_to_px(ann_field, to) {
                        if let Ok(mut ol) = objects.lock() {
                            ol.resize_object(sel, cp, p);
                        }
                    }
                } else if let Some(idx) = ts.moving {
                    if let (Some(a), Some(b)) = (
                        point_to_px(ann_field, ts.move_last),
                        point_to_px(ann_field, to),
                    ) {
                        if let Ok(mut ol) = objects.lock() {
                            ol.move_object(idx, b.0 - a.0, b.1 - a.1);
                        }
                    }
                    ts.move_last = to;
                } else {
                    match ts.tool {
                        Some(Tool::Pencil | Tool::Mosaic) => ts.stroke_points.push(to),
                        Some(Tool::Eraser) => ts.erase_points.push(to),
                        _ => {}
                    }
                }
                ts.last = to;
            }
            if released && ts.dragging {
                ts.dragging = false;
                let a = ts.anchor;
                let b = clamp_pt(here);
                // 收口顺序：抓取那一段（改形或整体拖动）只收尾——begin_move 已压快照、几何已
                // 逐帧改好，**保留 selected** 让控制点继续常显；抓着选框那一段在这一格把
                // 逐帧算好的框正式交还状态机（release 顺带最后一次 drag，空白单击还旧框）；
                // 两者都没发生才落到"画新的"那一大段。
                let cropping = std::mem::take(&mut ts.crop_moving);
                let grabbed = std::mem::take(&mut ts.grab_press);
                ts.resize_cp = None;
                ts.moving = None;
                if cropping {
                    next.release(&field, here, ts.aspect_lock);
                    changed = true;
                } else if grabbed {
                    // 位置/形状已在拖拽中逐帧改完，这里不重复动对象列表。
                } else if let (Some(pa), Some(pb)) =
                    (point_to_px(ann_field, a), point_to_px(ann_field, b))
                {
                    if let Some(scale) = ann_field.scale() {
                        let width = THICKNESS[ts.cur().thickness_idx] * scale;
                        let color = PALETTE[ts.cur().color_idx];
                        // 线样式（CHG-017 REQ-001/003）：落墨读**当前工具自己那一格**，
                        // 与第二颗样式药丸写的、拖动预览画的三处同源（不许"示例虚、落墨实"）。
                        let style = ts.cur().line_style;
                        match ts.tool {
                            Some(Tool::Rect) => {
                                let rect = ann_field.clamp(Rect::from_two_pos(a, b));
                                if rect.width() > 0.0 && rect.height() > 0.0 {
                                    if let Some(px_rect) = ann_field.to_pixels(rect) {
                                        if let Ok(mut ol) = objects.lock() {
                                            ol.push(AnnoObject {
                                                shape: Shape::Rect {
                                                    a: (px_rect.x, px_rect.y),
                                                    b: (
                                                        px_rect.x + px_rect.w,
                                                        px_rect.y + px_rect.h,
                                                    ),
                                                    width,
                                                    color,
                                                    style,
                                                },
                                                erased: Vec::new(),
                                            });
                                        }
                                    }
                                }
                            }
                            Some(Tool::Line) => {
                                if let Ok(mut ol) = objects.lock() {
                                    ol.push(AnnoObject {
                                        shape: Shape::Line {
                                            a: pa,
                                            b: pb,
                                            width,
                                            color,
                                            style,
                                        },
                                        erased: Vec::new(),
                                    });
                                }
                            }
                            Some(Tool::Arrow) => {
                                if let Ok(mut ol) = objects.lock() {
                                    ol.push(AnnoObject {
                                        shape: Shape::Arrow {
                                            from: pa,
                                            to: pb,
                                            width,
                                            color,
                                            style,
                                        },
                                        erased: Vec::new(),
                                    });
                                }
                            }
                            Some(Tool::Pencil) => {
                                let pts: Vec<(f32, f32)> = ts
                                    .stroke_points
                                    .iter()
                                    .filter_map(|&p| point_to_px(ann_field, p))
                                    .collect();
                                ts.stroke_points.clear();
                                if !pts.is_empty() {
                                    if let Ok(mut ol) = objects.lock() {
                                        ol.push(AnnoObject {
                                            shape: Shape::Pencil {
                                                points: pts,
                                                width,
                                                color,
                                                style,
                                            },
                                            erased: Vec::new(),
                                        });
                                    }
                                }
                            }
                            Some(Tool::Eraser) => {
                                let pts: Vec<(f32, f32)> = ts
                                    .erase_points
                                    .iter()
                                    .filter_map(|&p| point_to_px(ann_field, p))
                                    .collect();
                                ts.erase_points.clear();
                                if !pts.is_empty() {
                                    if let Ok(mut ol) = objects.lock() {
                                        ol.erase_pen(pts, width * 3.0);
                                    }
                                }
                            }
                            Some(Tool::Mosaic) => {
                                // 涂抹式：整段轨迹转物理像素，建一个 Mosaic 对象（brush 轨迹＋块度）。
                                let pts: Vec<(f32, f32)> = ts
                                    .stroke_points
                                    .iter()
                                    .filter_map(|&p| point_to_px(ann_field, p))
                                    .collect();
                                ts.stroke_points.clear();
                                if !pts.is_empty() {
                                    let block = (MOSAIC_BLOCK_PT * scale).round().max(1.0) as u32;
                                    if let Ok(mut ol) = objects.lock() {
                                        ol.push(AnnoObject {
                                            shape: Shape::Mosaic {
                                                points: pts,
                                                width,
                                                block,
                                            },
                                            erased: Vec::new(),
                                        });
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if ts.dragging {
                child.request_repaint();
            }
        }
        // 滚轮改选框大小（用户 2026-11-19 第二次口径）：**一格滚轮＝宽高各 1 像素**，横纵一起动。
        // 数的是**滚轮事件本身**，不是那个平滑累计量：累计量对"鼠标一格算多少点"没有稳定定义
        // （触控板一次挥动能给上百），拿它换算就还是上一版那种"一跳一大截"。
        // 固定点只有中心（走 `resize_keep_center`）；生效条件：有有效框、指针落在框上、
        // 没压在药丸或浮层上、文字输入没开、而且不在拖框途中。
        let natural = crate::system::mouse::natural_scrolling();
        let notches = child.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    // 方向定死于 2026-12-03 真机：他关着"自然滚动"，向上滚 `delta_y` 为正、
                    // 框却变小——旧代码把符号取负是当初猜的，等于替用户猜了他的设置。
                    // 符号按系统偏好换算成"物理向上＝放大"（`wheel_notches`），两种设置都对。
                    egui::Event::MouseWheel { delta, .. } => {
                        let d = wheel_notches(delta.y, natural);
                        tracing::debug!(delta_y = delta.y, natural, notch = d, "滚轮进几何");
                        (d != 0.0).then_some(d.signum())
                    }
                    _ => None,
                })
                .sum::<f32>()
        });
        if notches != 0.0
            && !next.dragging
            && ts.text_input.is_none()
            && !on_bar
            && !ui.ctx().is_pointer_over_egui()
        {
            if let Some(rect) = next.rect.filter(|rect| rect.contains(here)) {
                if let Some(px) = field.to_pixels(rect) {
                    let (w_px, raw_h) = wheel_step_px((px.w, px.h), notches);
                    // 锁比例时滚轮也不能把比例滚歪：一格两轴各 +1 像素会让比例慢慢漂，
                    // 这里以**宽**为准反推高（与输入格同一支 locked_pair，不各写一份）。
                    let h_px = match ts.aspect_lock {
                        Some(r) => (w_px / r).max(MIN_CROP_PX),
                        None => raw_h,
                    };
                    let zoomed = resize_keep_center(rect, w_px, h_px, field);
                    if zoomed != rect {
                        next.rect = Some(zoomed);
                        changed = true;
                    }
                }
            }
        }
        // 拖动中的矢量预览：与落层同一份几何、同一个色，松手落下去的就是看到的那个。
        // 抓着重画对象（ts.moving 有值）时不画新形状预览；铅笔/橡皮改成"累积后建对象"，
        // 不再实时落像素，所以这里补上它们的拖拽预览（铅笔=累积折线，橡皮=淡白擦痕）。
        if ts.dragging && !ts.crop_moving && ts.moving.is_none() && ts.resize_cp.is_none() {
            let c = PALETTE[ts.cur().color_idx];
            let w = THICKNESS[ts.cur().thickness_idx];
            let style = ts.cur().line_style;
            let stroke = egui::Stroke::new(w, egui::Color32::from_rgb(c[0], c[1], c[2]));
            let painter = ui.painter();
            match ts.tool {
                Some(Tool::Rect) => {
                    let rect = ann_field.clamp(Rect::from_two_pos(ts.anchor, here));
                    if style == LineStyle::Solid {
                        painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
                    } else {
                        // 四条边各走一次切段：与落墨（annotate 里框的四边同一条 dash_segments）
                        // 同一个画法，松手前后不许看到两种线
                        for (a, b) in [
                            (rect.left_top(), rect.right_top()),
                            (rect.right_top(), rect.right_bottom()),
                            (rect.right_bottom(), rect.left_bottom()),
                            (rect.left_bottom(), rect.left_top()),
                        ] {
                            stroke_by_style(painter, a, b, style, w, stroke);
                        }
                    }
                }
                Some(Tool::Line) => {
                    stroke_by_style(painter, ts.anchor, here, style, w, stroke);
                }
                Some(Tool::Arrow) => {
                    // 杆随样式切段、**头始终是实的**（与 paint_shape 里箭头的画法一致）
                    stroke_by_style(painter, ts.anchor, here, style, w, stroke);
                    // 头的几何与落层读同一份（annotate::arrow_head），预览即所得
                    let [h1, h2] = crate::system::annotate::arrow_head(
                        (ts.anchor.x, ts.anchor.y),
                        (here.x, here.y),
                        THICKNESS[ts.cur().thickness_idx],
                    );
                    painter.line_segment([here, pos2(h1.0, h1.1)], stroke);
                    painter.line_segment([here, pos2(h2.0, h2.1)], stroke);
                }
                Some(Tool::Pencil) => {
                    if ts.stroke_points.len() < 2 {
                        if let Some(&p) = ts.stroke_points.first() {
                            painter.circle_filled(
                                p,
                                THICKNESS[ts.cur().thickness_idx] / 2.0,
                                egui::Color32::from_rgb(c[0], c[1], c[2]),
                            );
                        }
                    } else {
                        for pair in ts.stroke_points.windows(2) {
                            stroke_by_style(painter, pair[0], pair[1], style, w, stroke);
                        }
                    }
                }
                Some(Tool::Eraser) => {
                    let er = egui::Stroke::new(
                        THICKNESS[ts.cur().thickness_idx] * 3.0,
                        egui::Color32::from_white_alpha(60),
                    );
                    if ts.erase_points.len() < 2 {
                        if let Some(&p) = ts.erase_points.first() {
                            painter.circle_filled(
                                p,
                                THICKNESS[ts.cur().thickness_idx] * 1.5,
                                egui::Color32::from_white_alpha(60),
                            );
                        }
                    } else {
                        for pair in ts.erase_points.windows(2) {
                            painter.line_segment([pair[0], pair[1]], er);
                        }
                    }
                }
                Some(Tool::Mosaic) => {
                    // 涂抹式预览：淡白宽线沿笔迹示意"涂到哪打到哪"（不再是方框）。
                    let mo = egui::Stroke::new(
                        THICKNESS[ts.cur().thickness_idx] * 3.0,
                        egui::Color32::from_white_alpha(40),
                    );
                    if ts.stroke_points.len() < 2 {
                        if let Some(&p) = ts.stroke_points.first() {
                            painter.circle_filled(
                                p,
                                THICKNESS[ts.cur().thickness_idx] * 1.5,
                                egui::Color32::from_white_alpha(40),
                            );
                        }
                    } else {
                        for pair in ts.stroke_points.windows(2) {
                            painter.line_segment([pair[0], pair[1]], mo);
                        }
                    }
                }
                _ => {}
            }
        }

        // 选中态可视化（CHG-016 T-004，Q-004"选中即常显一档"）：给选中的那件对象描一圈淡白
        // 选中框，有可拖控制点的（框 4 角、直线/箭头 2 端点）在角上画小白方块——拖它们即改形。
        // 铅笔/马赛克/序号/文字无角点，只描框示意"选中可整体移动/改样式/删除"。控制点是物理
        // 像素坐标，换算回点空间（px_to_point）才画在对的位置。
        // 框读 `ink_box`（含笔宽／块度／箭头翼）不是 `bbox`（纯几何中心线）：后者给撤销重映射用，
        // 拿它画框会让涂一条水平马赛克时框成正好压在带子中间的一根细线——看着像没选中。
        if let Some(sel) = ts.selected {
            if let Ok(ol) = objects.lock() {
                if let Some(obj) = ol.objects.get(sel) {
                    let (bx0, by0, bx1, by1) = obj.ink_box();
                    if let (Some(tl), Some(br)) = (
                        px_to_point(ann_field, (bx0, by0)),
                        px_to_point(ann_field, (bx1, by1)),
                    ) {
                        ui.painter().rect_stroke(
                            Rect::from_two_pos(tl, br),
                            0.0,
                            egui::Stroke::new(1.0, egui::Color32::from_white_alpha(150)),
                            egui::StrokeKind::Middle,
                        );
                    }
                    for cp in obj.control_points() {
                        if let Some(pp) = px_to_point(ann_field, cp) {
                            let box_rect = Rect::from_center_size(pp, Vec2::splat(CP_BOX_PT));
                            ui.painter()
                                .rect_filled(box_rect, 1.0, egui::Color32::WHITE);
                            ui.painter().rect_stroke(
                                box_rect,
                                1.0,
                                egui::Stroke::new(1.0, egui::Color32::from_gray(80)),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                }
            }
        }

        // 笔刷光标反馈（用户 2026-11-18 要）：选中铅笔/橡皮/马赛克时，鼠标尖画一个跟粗细
        // 挂钩的圈，让人看得出要涂多宽。落在药丸/下拉浮层上、或指针不在画布内时不画。
        if matches!(ts.tool, Some(Tool::Pencil | Tool::Eraser | Tool::Mosaic))
            && !on_bar
            && !ui.ctx().is_pointer_over_egui()
            && ann_field.bounds.contains(here)
        {
            let r = match ts.tool {
                Some(Tool::Pencil) => THICKNESS[ts.cur().thickness_idx] / 2.0,
                _ => THICKNESS[ts.cur().thickness_idx] * 1.5,
            };
            ui.painter().circle_stroke(
                here,
                r.max(2.0),
                egui::Stroke::new(1.0, egui::Color32::from_white_alpha(210)),
            );
        }

        // 动作条：**圆角药丸，浮在选区下方，放不下翻上方**；不许铺满整幅图宽（REQ-103）。
        // 宽度按内容定（[`bar_width`]），版式照贴图那条已批准药丸（`pill.rs`）：两端让出
        // `SIDE_PAD`、颗间 `BTN_GAP`、整行在 `BAR_H` 里垂直居中——不再齐平顶格、右边空一大截。
        // 样式改动的落点只有一处（用户 2026-11-30 定）：**选中了对象就改那一件，没选中才改
        // 工具自己的赋予档**——两处都在下面那颗里判，判据是 `pill_target` 那一个值。
        // 以前是"两颗都画完之后拿 pre_style 与 pre_selected 再对一次"，于是切工具那一帧
        // 上一件的选中还在，新工具的默认档会被静默盖到刚选中的那件对象上（D-52）。
        // 宽高格的焦点门用的是**上一帧**的状态（上面那段键位已经拿它判过了）；这里先清掉，
        // 再由下面那两格按这一帧的实际焦点重新点亮——不清就会永远卡在「还在编辑」。
        ts.size_focused = false;

        // 这一帧只量一次：底色矩形与两格的 desired_width 都从这三个数出
        let (strip_now, w_cell, h_cell) = next.size_px(&field).map_or((0.0, 0.0, 0.0), |px| {
            readout_sizes(ui, &ts.size_w_text, &ts.size_h_text, px)
        });
        if let Some((bar, style_bar, readout)) = bars_of(
            &next,
            &field,
            props,
            next.size_px(&field).map(|_| Vec2::new(strip_now, BAR_H)),
        ) {
            // 用 Area 浮在遮罩之上：药丸的位置跟着选区算，不占窗口布局（占位会把图片挤走）。
            // Area 原点左移一格 SIDE_PAD，下面那一行就从药丸左缘往里 SIDE_PAD 处起摆。
            egui::Area::new(Id::NULL.with("ice-selection.bar"))
                .fixed_pos(bar.min + egui::vec2(bar::SIDE_PAD, 0.0))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    // 底色就画在 `bar` 那一块。这里曾经写成 `Rect::from_min_size(Pos2::ZERO, bar.size())`，
                    // 而 Area 的 painter 用的是**全局**坐标——于是底色跑到屏幕左上角去了，
                    // 药丸本体只剩三颗线稿浮在画面上（真机逐点量到：(0,0) 处有一块 36 的暗档，
                    // 而选区下方那一块仍是 132 的画面对比）。`bar` 是全局矩形，与 Area 原点无关。
                    ui.painter().rect_filled(bar, bar.height() / 2.0, BAR_BG);
                    ui.spacing_mut().item_spacing.x = bar::BTN_GAP;
                    ui.allocate_ui_with_layout(
                        egui::vec2(bar.width() - 2.0 * bar::SIDE_PAD, bar.height()),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            // 工具颗在前、确认三颗在后：**画框 / 箭头 / 直线 / 铅笔 /
                            // 序号 / 文字 / 马赛克 / 橡皮 / 复制 / 保存 / 对勾**（对勾最后，
                            // 用户 2026-11-17）。对勾就是"完成并钉住"（他原话"点对勾和固定到
                            // 屏幕上是一样的"）；栏里不放「取消」——esc 与右键承担。图标全是
                            // **线稿**，不用字符（本仓出过字符显示成方块的缺陷）。
                            for icon in BAR_ICONS {
                                let active = tool_of(icon).is_some() && ts.tool == tool_of(icon);
                                if icon_button(ui, icon, active).clicked() {
                                    if let Some(t) = tool_of(icon) {
                                        // 工具开关只改这一扇窗自己的运行态：不推意图、不叫主窗
                                        // （推意图的出口只有确认三颗，形状核查盯死三个）。
                                        // 开着的文字输入先落层，不许跟着切换丢字。
                                        commit_text_input(&mut ts, &objects, ann_field);
                                        ts.tool = if ts.tool == Some(t) { None } else { Some(t) };
                                        ts.dragging = false;
                                        // 切工具 = 换手上要画的活，选中态、控制点、抓取标记与
                                        // 抓着选框那一段一并作废，
                                        // 否则上一件的控制点会跟着新工具浮在画面上。
                                        ts.selected = None;
                                        ts.resize_cp = None;
                                        ts.grab_press = false;
                                        ts.crop_moving = false;
                                        continue;
                                    }
                                    // 确认必须带上**这扇窗自己的框**：主窗不用再猜是哪块屏
                                    let out = match (icon, next.rect) {
                                        (BarIcon::Check, Some(rect)) => {
                                            MaskOut::Confirm { display, rect }
                                        }
                                        (BarIcon::Copy, Some(rect)) => {
                                            MaskOut::ConfirmCopy { display, rect }
                                        }
                                        (BarIcon::Save, Some(rect)) => {
                                            MaskOut::ConfirmSave { display, rect }
                                        }
                                        // 还没框就先不响应：不猜一个全屏框给用户，那比不响应更糟
                                        _ => continue,
                                    };
                                    // 成品里需要包含正在输入的那条字
                                    commit_text_input(&mut ts, &objects, ann_field);
                                    if let Ok(mut queue) = slot.lock() {
                                        queue.push(out);
                                    }
                                    wake_root(&root);
                                }
                            }
                            // 第一颗**到此为止**：只有线稿的工具颗与确认三颗，没有任何属性下拉。
                            // 属性全部在下面那一颗（用户 2026-11-23 裁定），两处同时挂同一个槽
                            // 就会互相盖掉——上一版给不展开第二颗的工具留的那两颗，正是这次要搬走的。
                        },
                    );
                });
            // 第二颗属性药丸（CHG-017 REQ-001 改判到 v0.3）：**这一帧 `props` 非空才建这个 Area**。
            // 空表时连矩形都不算——不许为不存在的第二颗留白（宽度、高度、翻转判据三处都不计它）。
            if let Some(sb) = style_bar {
                egui::Area::new(Id::NULL.with("ice-selection.style-bar"))
                    .fixed_pos(sb.min + egui::vec2(bar::SIDE_PAD, 0.0))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        ui.painter().rect_filled(sb, sb.height() / 2.0, BAR_BG);
                        ui.spacing_mut().item_spacing.x = bar::BTN_GAP;
                        ui.allocate_ui_with_layout(
                            egui::vec2(sb.width() - 2.0 * bar::SIDE_PAD, sb.height()),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                // 每项一颗**下拉**（用户 2026-11-19："都做成下拉"），
                                // 显示哪几项与上面算宽度、算命中读的是同一份 `props`。
                                if let Some(target) = pill {
                                    // 归属定完再画：**显示与写回同一个 struct**，落墨读工具那一格、
                                    // 选中态读对象那一件（用户 2026-11-30 的口径）。上一版这里
                                    // 画的是"工具那一格"，选中态改的却是对象，于是鼠标改了铅笔
                                    // 的绿色、点直线后面板还绿着而线其实是红的（D-52）。
                                    let seed = match target {
                                        Pill::Assign(tool) => ts.styles[style_slot(tool)],
                                        Pill::Object(idx) => objects
                                            .lock()
                                            .ok()
                                            .and_then(|ol| {
                                                ol.objects.get(idx).map(|o| {
                                                    object_style(
                                                        &o.shape,
                                                        ann_field.scale().unwrap_or(0.0),
                                                    )
                                                })
                                            })
                                            .unwrap_or_default(),
                                    };
                                    let mut working = seed;
                                    style_dropdowns(ui, &mut working, props);
                                    if working != seed {
                                        match target {
                                            Pill::Assign(tool) => {
                                                ts.styles[style_slot(tool)] = working
                                            }
                                            Pill::Object(idx) => {
                                                restyle_selected(
                                                    &objects,
                                                    ann_field,
                                                    idx,
                                                    working.thickness_idx,
                                                    working.color_idx,
                                                    restyle_line_style(
                                                        props.contains(&Prop::LineStyle),
                                                        working.line_style,
                                                    ),
                                                );
                                                // 改的是对象、`ts` 没变，下面那句"工具态变了才叫醒自己"
                                                // 这一帧不会点亮——不补这一下，改完颜色要等下一次
                                                // 指针移动才看得出。
                                                child.request_repaint();
                                            }
                                        }
                                    }
                                }
                            },
                        );
                    });
            }

            // 宽高读数条（CHG-017 REQ-005 ＋ 用户 2026-11-19 那句"大小还不在左上角"）：
            // 贴在**选区左上角**，不再挂在药丸末段——位置由 `bar::readout_rect` 一处算，
            // 生效/校验/回填仍走 `size_cell` 那一支，三条护栏（回车、command+c、esc）一字不动。
            if let (Some(ro), Some((now_w, now_h))) = (readout, next.size_px(&field)) {
                // 这一帧被改的是哪一根轴（true=宽）：锁比例时要按这根反推另一根。
                let mut typed: Option<(bool, f32)> = None;
                egui::Area::new(Id::NULL.with("ice-selection.size-readout"))
                    .fixed_pos(ro.min + egui::vec2(bar::SIDE_PAD, 0.0))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        ui.painter().rect_filled(ro, ro.height() / 2.0, BAR_BG);
                        ui.allocate_ui_with_layout(
                            egui::vec2(ro.width() - 2.0 * bar::SIDE_PAD, ro.height()),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = bar::BTN_GAP;
                                // 与下拉同一份暗色底：不套就是"深色浮条里嵌两个白输入框"（155 那轮同族）
                                let dark = dropdown_visuals(ui);
                                ui.scope(|ui| {
                                    *ui.visuals_mut() = dark;
                                    if let Some(w) = size_cell(
                                        ui,
                                        &mut ts.size_w_text,
                                        CellSpec {
                                            salt: "ice-selection.size-w",
                                            actual_px: now_w,
                                            max_px: field.px.x,
                                            cell_pt: w_cell,
                                        },
                                        display,
                                        &mut ts.size_focused,
                                    ) {
                                        typed = Some((true, w));
                                    }
                                    // 中间的「×」占定宽，不参与任何计算：给眼睛看的分隔
                                    let sep = ui.allocate_space(egui::vec2(SIZE_SEP_W, 0.0)).1;
                                    ui.painter().text(
                                        sep.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "×",
                                        egui::TextStyle::Body.resolve(ui.style()),
                                        egui::Color32::from_gray(170),
                                    );
                                    if let Some(h) = size_cell(
                                        ui,
                                        &mut ts.size_h_text,
                                        CellSpec {
                                            salt: "ice-selection.size-h",
                                            actual_px: now_h,
                                            max_px: field.px.y,
                                            cell_pt: h_cell,
                                        },
                                        display,
                                        &mut ts.size_focused,
                                    ) {
                                        typed = Some((false, h));
                                    }
                                    // 锁按钮（REQ-006）：锁住**此刻**的比例，不改当前框的尺寸；
                                    // 再按一下解除。原创线稿、不用字符（D-5 那族前科）。
                                    if lock_button(ui, ts.aspect_lock.is_some()).clicked() {
                                        ts.aspect_lock =
                                            toggle_aspect(ts.aspect_lock, (now_w, now_h));
                                    }
                                });
                            },
                        );
                    });
                if let Some((by_width, value)) = typed {
                    // 锁着就以这一根轴反推另一根（同一支 `locked_pair`，滚轮也走它）；
                    // 没锁就是"这根听你的、那根保持原样"。
                    let other = if by_width { now_h } else { now_w };
                    let (w, h) = locked_pair(by_width, value, other, ts.aspect_lock);
                    if let Some(rect) = next.rect {
                        let sized = resize_keep_center(rect, w, h, field);
                        if next.rect != Some(sized) {
                            next.rect = Some(sized);
                            changed = true;
                        }
                    }
                }
            }
        }
        // 工具态写回：与选区那格同形（带轮号），变了才写、才叫醒自己。
        // **必须放在药丸循环之后**：工具开关在那循环里才拨动，写回若抢在它前面，
        // 拨动的结果存不进去、下一帧读回还是旧态——真机报的"工具按钮点了没反应"
        // 正是这条顺序错（D-44）。落层那一笔也在这里被看见：revision 变了下一帧重传纹理。
        // 选框那一份的写回**挪到两颗药丸都画完之后**：REQ-005 那两个宽高输入格就在药丸里，
        // 提交与否要在那一段才判得出来。写回留在原处就会「改了不生效、下一帧又被同步回原尺寸」，
        // 与 D-44 那条「工具写回必须排在药丸循环之后」是同一个顺序错。
        if changed {
            if next.rect.is_some() {
                mark_selection(&root, frozen_id);
            }
            ui.ctx()
                .data_mut(|d| d.insert_temp(sel_key(display), (frozen_id, next)));
            // 自己叫醒自己：指针事件只到这一扇子窗，不叫它重画，框就停在上一次画出来的样子
            // （"拖了没框/一闪一闪"的根在这儿，与绕不绕主窗无关）
            child.request_repaint();
            // 这里**不**叫主窗：拖动与悬停每帧都在变，主窗那一侧没有要跟着变的东西，
            // 每帧把它叫醒一次正是 D-31~D-35 那一族。要它醒的只有"推进槽里的那一刻"。
        }
        if ts != tool_before {
            ui.ctx()
                .data_mut(|d| d.insert_temp(tool_key(display), (frozen_id, ts.clone())));
            child.request_repaint();
        }
    });
}

/// 栏里那几颗，顺序就是显示顺序。**对勾排在最后**（用户 2026-11-17 原话"把对号往最后放"）；
/// 栏里不放「取消」（esc 与右键承担）。加一颗要改这张表，宽度测试与形状核查会先响。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarIcon {
    /// 鼠标/选择（二次编辑唯一入口，排在最前）
    Select,
    /// 画框（标注工具；再点一次或 esc 退出）
    Rect,
    /// 带箭头的线
    Arrow,
    /// 直线
    Line,
    /// 铅笔
    Pencil,
    /// 序号标
    Number,
    /// 文字
    Text,
    /// 马赛克
    Mosaic,
    /// 橡皮
    Eraser,
    /// 完成 = 钉到屏幕上
    Check,
    Copy,
    Save,
}

pub const BAR_ICONS: [BarIcon; 12] = [
    BarIcon::Select,
    BarIcon::Rect,
    BarIcon::Arrow,
    BarIcon::Line,
    BarIcon::Pencil,
    BarIcon::Number,
    BarIcon::Text,
    BarIcon::Mosaic,
    BarIcon::Eraser,
    BarIcon::Copy,
    BarIcon::Save,
    BarIcon::Check,
];

/// 一颗线稿图标按钮：自己画（两段线/两块圆角框/一个盘子加一支箭头），返回是否被点。
///
/// 为什么不用 `ui.button("✔")`：字符依赖字体，本仓因为字符图标出过显示成方块的缺陷（D-5 那一族）。
fn icon_button(ui: &mut egui::Ui, icon: BarIcon, active: bool) -> egui::Response {
    let size = egui::vec2(ICON_W, ICON_W);
    let (id, rect) = ui.allocate_space(size);
    let response = ui.interact(rect, id, egui::Sense::click());
    let rect = rect.shrink(4.0);
    let ink = if response.hovered() || active {
        egui::Color32::WHITE
    } else {
        egui::Color32::from_rgb(0xC8, 0xCA, 0xCF)
    };
    let stroke = egui::Stroke::new(1.6, ink);
    let painter = ui.painter();
    if active {
        // 激活中的工具：一圈淡底把它与"还没点"的颗分开。必须用 from_white_alpha——
        // 之前写成 from_rgba_premultiplied(255,255,255,30)：预乘 alpha 下色值(255)远大于
        // alpha(30)不合法，合成时颜色饱和成一整块实心白，把白色图标盖得看不见（用户 2026-11-18
        // 真机拍照报"选中工具纯白什么都看不到"）。from_white_alpha 才是正确的淡白。
        painter.rect_filled(rect.expand(3.0), 5.0, egui::Color32::from_white_alpha(30));
    }
    // 统一内容框：所有图标画进同一个居中方框，保证高矮一致、垂直居中（用户 2026-11-18：
    // 之前各图标占的竖直范围不一样，一排看着高低不齐）。p(fx,fy) 把 0..1 映射进这个公共框。
    let cbox = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(rect.width() * 0.86, rect.height() * 0.86),
    );
    let p = |fx: f32, fy: f32| {
        egui::pos2(
            cbox.min.x + cbox.width() * fx,
            cbox.min.y + cbox.height() * fy,
        )
    };
    match icon {
        BarIcon::Select => {
            // 鼠标光标线稿（二次编辑唯一入口，排最前）：经典箭头指针轮廓，画进公共框。
            // 轮廓在尾柄处是凹的——不许用 convex_polygon（填充按凸包算，尾弯会被盖成实心），
            // 用闭合折线描边，不填实，与整排线稿同一语言。
            let poly = [
                p(0.22, 0.06),
                p(0.80, 0.52),
                p(0.52, 0.55),
                p(0.64, 0.92),
                p(0.46, 0.92),
                p(0.36, 0.58),
                p(0.22, 0.70),
            ];
            painter.add(egui::Shape::closed_line(poly.into_iter().collect(), stroke));
        }
        BarIcon::Rect => {
            // 方框线稿：与它落下去的形状同一个读法
            painter.rect_stroke(
                egui::Rect::from_min_max(p(0.06, 0.06), p(0.94, 0.94)),
                2.0,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        BarIcon::Arrow => {
            // 斜方向箭头：左下到右上一支杆，尖端两段短线成头
            painter.line_segment([p(0.10, 0.90), p(0.90, 0.10)], stroke);
            painter.line_segment([p(0.90, 0.10), p(0.42, 0.10)], stroke);
            painter.line_segment([p(0.90, 0.10), p(0.90, 0.58)], stroke);
        }
        BarIcon::Line => {
            // 斜方向直线：与箭头同一根杆，没有头
            painter.line_segment([p(0.10, 0.90), p(0.90, 0.10)], stroke);
        }
        BarIcon::Pencil => {
            // 铅笔线稿：拉满公共框对角、笔身够粗（和其它图标同高）。
            let tip = p(0.10, 0.90);
            let (cone_l, cone_r) = (p(0.326, 0.830), p(0.170, 0.674));
            let (back_l, back_r) = (p(0.844, 0.312), p(0.688, 0.156));
            // 笔身两条长边 + 尾封口
            painter.line_segment([cone_l, back_l], stroke);
            painter.line_segment([cone_r, back_r], stroke);
            painter.line_segment([back_l, back_r], stroke);
            // 削尖三角头两条斜边收到笔尖
            painter.line_segment([cone_l, tip], stroke);
            painter.line_segment([cone_r, tip], stroke);
            // 锥底与笔身分隔线
            painter.line_segment([cone_l, cone_r], stroke);
            // 铅芯：靠近尖端一小段填实
            painter.add(egui::Shape::convex_polygon(
                vec![tip, p(0.168, 0.876), p(0.121, 0.829)],
                ink,
                egui::Stroke::NONE,
            ));
        }
        BarIcon::Number => {
            // 序号标线稿：一个圆 + 里面两段线画的「1」（竖杆 + 顶部小旗），
            // 与它落下去的实心圆 + 白数字同一个读法。不用字符字形（依赖字体）。
            painter.circle_stroke(cbox.center(), cbox.width() * 0.46, stroke);
            painter.line_segment([p(0.50, 0.28), p(0.50, 0.72)], stroke);
            painter.line_segment([p(0.38, 0.40), p(0.50, 0.28)], stroke);
        }
        BarIcon::Text => {
            // 文字线稿：一个「T」——顶上一横 + 中间一竖（撑满公共框，和别的同高）
            painter.line_segment([p(0.16, 0.14), p(0.84, 0.14)], stroke);
            painter.line_segment([p(0.50, 0.14), p(0.50, 0.86)], stroke);
        }
        BarIcon::Mosaic => {
            // 马赛克线稿：2×2 棋盘格，对角两格实心、两格描边——
            // 与它落下去的"一块一色"像素化同一个读法。
            let (hw, hh) = (cbox.width() / 2.0, cbox.height() / 2.0);
            let cell = |cx: f32, cy: f32| {
                egui::Rect::from_min_size(
                    egui::pos2(cbox.min.x + cx * hw, cbox.min.y + cy * hh),
                    egui::vec2(hw, hh),
                )
            };
            painter.rect_filled(cell(0.0, 0.0), 0.0, ink);
            painter.rect_filled(cell(1.0, 1.0), 0.0, ink);
            painter.rect_stroke(cell(1.0, 0.0), 0.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(cell(0.0, 1.0), 0.0, stroke, egui::StrokeKind::Inside);
        }
        BarIcon::Eraser => {
            // 橡皮线稿：一块**斜放的长方形**（长边≈短边的 2.5 倍），靠擦痕那一端填实当橡皮头，
            // 下沿只留一短条擦痕。坐标全在 `ERASER_CORNERS` 里，长宽比由测试钉住——
            // 上一版四个点几乎等距，画出来是个菱形，用户 2026-11-23 说"橡皮擦的按钮有点扁扁的"。
            let [q0, q1, q2, q3] = ERASER_CORNERS.map(|(fx, fy)| p(fx, fy));
            let [e0, e1] = ERASER_HEAD.map(|(fx, fy)| p(fx, fy));
            painter.add(egui::Shape::convex_polygon(
                vec![q0, q1, q2, q3],
                egui::Color32::TRANSPARENT,
                stroke,
            ));
            // 橡皮头那一小截填实（贴着擦痕的那一端）
            painter.add(egui::Shape::convex_polygon(
                vec![q3, q2, e0, e1],
                ink,
                stroke,
            ));
            // 擦痕只留一短条：横贯整颗会把重心压低，看着更扁
            painter.line_segment([p(0.10, 0.94), p(0.50, 0.94)], stroke);
        }
        BarIcon::Check => {
            // 两段线，短的那段从左边起头——和 某截图工具 那颗对勾同一个读法（画进公共框）。
            painter.line_segment([p(0.10, 0.52), p(0.40, 0.84)], stroke);
            painter.line_segment([p(0.40, 0.84), p(0.92, 0.14)], stroke);
        }
        BarIcon::Copy => {
            // 两框：后框偏右上、前框偏左下压住它一多半（>50%）；前框先实心填药丸底色再描边，
            // 后框被压部分的线条不透过前框（用户 2026-11-17 v0.2 裁定）。偏移取 0.20、框取 0.72：
            // 重叠率 (1-0.20/0.72)^2 ≈ 0.52 > 0.5，恰好"压住一多半"。
            let bw = cbox.width() * 0.68;
            let bh = cbox.height() * 0.68;
            let back = egui::Rect::from_min_size(
                egui::pos2(cbox.min.x + cbox.width() * 0.22, cbox.min.y),
                egui::vec2(bw, bh),
            );
            let front = egui::Rect::from_min_size(
                egui::pos2(cbox.min.x, cbox.min.y + cbox.height() * 0.22),
                egui::vec2(bw, bh),
            );
            painter.rect_stroke(back, 3.0, stroke, egui::StrokeKind::Inside);
            painter.rect_filled(
                front,
                3.0,
                egui::Color32::from_rgba_premultiplied(28, 28, 30, 235),
            );
            painter.rect_stroke(front, 3.0, stroke, egui::StrokeKind::Inside);
        }
        BarIcon::Save => {
            // 通用"下载/存到别处"：一支向下箭头（竖杆＋两段斜线成头）＋ 下方一条独立横线，
            // 不再是 U 形盘子（用户 2026-11-17 v0.2 裁定）。横线与箭头不相连。
            let top = p(0.50, 0.06);
            let tip = p(0.50, 0.62);
            painter.line_segment([top, tip], stroke);
            painter.line_segment([p(0.28, 0.40), tip], stroke);
            painter.line_segment([p(0.72, 0.40), tip], stroke);
            painter.line_segment([p(0.10, 0.88), p(0.90, 0.88)], stroke);
        }
    }
    let tip = match icon {
        BarIcon::Select => "选中、拖动、改大小、改粗细颜色、Delete 删除——都在这件工具下做",
        BarIcon::Rect => "在截图上画框（再点一次或按 esc 退出）",
        BarIcon::Arrow => "画带箭头的线（再点一次或按 esc 退出）",
        BarIcon::Line => "画直线（再点一次或按 esc 退出）",
        BarIcon::Pencil => "自由绘制（再点一次或按 esc 退出）",
        BarIcon::Number => {
            "点一下落一个序号，自动加一；落在已有序号上不再叠号（再点一次或按 esc 退出）"
        }
        BarIcon::Text => {
            "点空白输入文字；点已写好的字＝选中，选中后再点＝就地编辑（再点一次或按 esc 退出）"
        }
        BarIcon::Mosaic => "拖一块区域打码（再点一次或按 esc 退出）",
        BarIcon::Eraser => "擦掉画上去的痕迹（再点一次或按 esc 退出）",
        BarIcon::Check => "钉到屏幕上（与按回车相同）",
        BarIcon::Copy => "复制这张图到剪贴板",
        BarIcon::Save => "存成文件",
    };
    response.on_hover_text(tip)
}

// ── CHG-017 REQ-001 / REQ-004：第二颗样式药丸的三件呈现 ──────────────────────

/// 药丸本体的底色。**主药丸与第二颗读这一处**——REQ-001 要两颗是同一套暗色 visuals 语言，
/// 两处各写一遍 RGBA 迟早分岔成"两条颜色不一样的药丸"。
const BAR_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(28, 28, 30, 235);

/// 下拉里的**示例线**：在一格横向区间内画一条按线样式切段的线，收起状态与弹层里每一项
/// 都读这一处。画它走的正是落墨那个切段函数（[`stroke_by_style`]→`dash_segments`），
/// 所以"看到的虚线"就是"画下去的虚线"；疏密跟着粗细档变——段长本来就是粗细的倍数，
/// 用统一细线画四档会长得一样，等于没给读数。右边让 16 点是留给下拉那颗箭头的。
fn sample_line(
    painter: &egui::Painter,
    rect: Rect,
    style: LineStyle,
    width: f32,
    color: egui::Color32,
) {
    stroke_by_style(
        painter,
        pos2(rect.min.x + 10.0, rect.center().y),
        pos2(rect.max.x - 16.0, rect.center().y),
        style,
        width,
        egui::Stroke::new(width.min(4.0), color),
    );
}

/// 色块在一格里的落点与半径：靠左让开文字位，弹层项与收起状态同一个读法。
fn swatch_at(rect: Rect) -> egui::Pos2 {
    pos2(rect.min.x + 14.0, rect.center().y)
}
const SWATCH_R: f32 = 5.5;

/// 下拉那颗的暗色 visuals（与药丸同底）。调用方 MUST 把它套进 `visuals_mut` 的 scope 里
/// （[`style_dropdowns`] 就是这么用的）：**不许 `ui.set_visuals`**——那看着像 Ui 的方法，
/// 实则 Ui Deref 到 Context、改的是全局，会把亮色主界面整排按钮的字也改白
/// （D-46，真机像素量到 238 对 247 的底）。
fn dropdown_visuals(ui: &egui::Ui) -> egui::Visuals {
    let mut dark = ui.visuals().clone();
    dark.widgets.inactive.bg_fill = egui::Color32::from_rgba_premultiplied(48, 48, 52, 235);
    dark.widgets.inactive.weak_bg_fill = egui::Color32::from_rgba_premultiplied(48, 48, 52, 235);
    dark.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(235));
    dark.widgets.hovered.bg_fill = egui::Color32::from_rgba_premultiplied(66, 66, 72, 245);
    dark.widgets.hovered.weak_bg_fill = egui::Color32::from_rgba_premultiplied(66, 66, 72, 245);
    dark
}

/// 属性控件的**唯一出处**：第二颗按 `props` 那一张表逐项画出下拉，一项一颗，不多画也不漏画。
/// 显示与写回都只碰传进来这**一份档**（`&mut ToolStyle`）：调用方按 [`pill_target`] 决定它是
/// 工具那一格还是选中那一件对象的档——两处各写迟早分岔成"下拉改了对象、第二颗只改默认"。
///
/// 呈现按 REQ-004 ＋ 用户 2026-11-19 那句"都做成下拉"：**线样式收示例线、大小收数字、
/// 颜色收色块**，收起与弹出都是这一样，一律不是"细/中/粗""红/黄/…"这种档名。
/// 槽宽与 [`style_bar`] 算总宽读的是同一处 [`Prop::slot_width`]（宽度算式与版式同源）。
fn style_dropdowns(ui: &mut egui::Ui, slot: &mut ToolStyle, props: &[Prop]) {
    let dark = dropdown_visuals(ui);
    let cur = *slot;
    let sample_w = THICKNESS[cur.thickness_idx];
    let sample_ink = egui::Color32::from_rgb(
        PALETTE[cur.color_idx][0],
        PALETTE[cur.color_idx][1],
        PALETTE[cur.color_idx][2],
    );
    ui.scope(|ui| {
        *ui.visuals_mut() = dark;
        for prop in props {
            match prop {
                // ① 线样式：示例线。项上的那条用**该项自己的样式**画（不是当前选中那项），
                //    选之前就看得出区别；按钮上那一条才跟着当前档走。
                Prop::LineStyle => {
                    let button = egui::ComboBox::from_id_salt("ice-selection.line-style")
                        .selected_text(" ")
                        .width(STYLE_OPT_W)
                        .show_ui(ui, |ui| {
                            for style in LINE_STYLES {
                                let item = ui.selectable_value(&mut slot.line_style, style, " ");
                                sample_line(ui.painter(), item.rect, style, sample_w, sample_ink);
                            }
                        });
                    sample_line(
                        ui.painter(),
                        button.response.rect,
                        cur.line_style,
                        sample_w,
                        sample_ink,
                    );
                }
                // ② 大小：数字（REQ-004 改的就是"细/中/粗"那三个档名）
                Prop::Thickness => {
                    egui::ComboBox::from_id_salt("ice-selection.thickness")
                        .selected_text(thickness_label(cur.thickness_idx))
                        .width(OPT_W)
                        .show_ui(ui, |ui| {
                            for i in 0..THICKNESS.len() {
                                ui.selectable_value(&mut slot.thickness_idx, i, thickness_label(i));
                            }
                        });
                }
                // ③ 颜色：色块。ComboBox 的按钮只认文字，所以给它两格空白占位、再把色块画在按钮
                //    自己的矩形上（后画的盖在字的位置上）；弹层里每一项同样画块，两处同一支函数。
                Prop::Color => {
                    let button = egui::ComboBox::from_id_salt("ice-selection.color")
                        .selected_text("  ")
                        .width(OPT_W)
                        .show_ui(ui, |ui| {
                            for i in 0..PALETTE.len() {
                                let item = ui.selectable_value(&mut slot.color_idx, i, "    ");
                                color_swatch(
                                    ui.painter(),
                                    swatch_at(item.rect),
                                    SWATCH_R,
                                    i,
                                    false,
                                );
                            }
                        });
                    color_swatch(
                        ui.painter(),
                        swatch_at(button.response.rect),
                        SWATCH_R,
                        cur.color_idx,
                        false,
                    );
                }
            }
        }
    });
}

/// 按线样式把一段线画出来：实线走整段（**逐字不变**，默认档不许被这一笔牵连），其余走
/// `annotate::dash_segments` 切段——示例线与拖动预览、落墨三处共用这一个函数，
/// 才不会出现"示例是虚的、画下去是实的"。
fn stroke_by_style(
    painter: &egui::Painter,
    a: egui::Pos2,
    b: egui::Pos2,
    style: LineStyle,
    width: f32,
    stroke: egui::Stroke,
) {
    if style == LineStyle::Solid {
        painter.line_segment([a, b], stroke);
        return;
    }
    for (s, e) in dash_segments((a.x, a.y), (b.x, b.y), style, width) {
        painter.line_segment([egui::pos2(s.0, s.1), egui::pos2(e.0, e.1)], stroke);
    }
}

/// 一块颜色色块：实心圆加一圈环。**选中给白环 2.0、未选中给灰环 1.0**——
/// REQ-004 那句"浅色块不许与药丸底糊在一起"靠的就是这圈环（药丸底是深色，
/// 白块本身有对比，黑块全靠灰环勾出边界）。
fn color_swatch(painter: &egui::Painter, at: egui::Pos2, r: f32, idx: usize, active: bool) {
    let c = PALETTE[idx];
    painter.circle_filled(at, r, egui::Color32::from_rgb(c[0], c[1], c[2]));
    painter.circle_stroke(
        at,
        r + 2.0,
        egui::Stroke::new(
            if active { 2.0 } else { 1.0 },
            if active {
                egui::Color32::WHITE
            } else {
                egui::Color32::from_gray(130)
            },
        ),
    );
}

/// 粗细档的读数：**数字而不是档名**（REQ-004）。档位值本来就是整数点，直接取整显示，
/// 与 `THICKNESS` 同源；扩档属另一次改判，本包不动档位数量。
fn thickness_label(idx: usize) -> String {
    format!("{}", THICKNESS[idx].round() as i32)
}

/// 动作条的行高（药丸）。**宽度不再写死**——按内容定（[`bar_width`]：全部线稿颗、一句尺寸
/// 读数、两端留白），它 SHALL NOT 跟着选区宽度变（用户那句"标注按钮怎么有背景"要的就是浮着
/// 的小条，不是一条 bar）。先前写死 300 而内容只占约一半，右边空一大截黑底，正是"排列好丑"那一条。
pub const BAR_H: f32 = 34.0;

/// 一颗线稿按钮的槽宽（点）。[`icon_button`] 占位与 [`bar_width`] 算宽都读这一处，
/// 改大改小两边一起动，不会分岔出"按钮挤出去 / 药丸留空"。
pub const ICON_W: f32 = 26.0;

/// 属性下拉里"大小"与"颜色"那两颗的定宽（点）：定宽而非按内容，换档换色时药丸宽度不跳。
/// 只在第二颗属性药丸里用到（v0.3 起主药丸不再有下拉），宽度经 [`Prop::slot_width`] 汇总。
pub const OPT_W: f32 = 46.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::annotate::text_layout;
    use egui::vec2;

    /// 主屏：1920×1080 的点、2 倍像素（**故意用非 1.0 的比例**——本机在线两屏都是 1.0，
    /// 无头里再写 1.0 就等于"拿 1.0 的读数冒充 2.0"，那是 CHG-009 事实 22 犯过的错）。
    fn main_screen() -> Field {
        Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0)),
            vec2(3840.0, 2160.0),
        )
    }

    /// 第二块屏：挂在左边、还往上多出 120（本机实测 `(-1920,-120) 1920x1200`）。
    /// 遮罩窗与屏对齐后窗口内是 0 起点，但**全局矩形**要能被同一套函数处理，所以这里
    /// 直接拿带负坐标的 bounds 喂进去——负 x 不许有任何特殊分支。
    fn left_screen_global() -> Field {
        Field::new(
            Rect::from_min_max(pos2(-1920.0, -120.0), pos2(0.0, 1080.0)),
            vec2(1920.0, 1200.0),
        )
    }

    fn drag_all_the_way(field: &Field, from: Pos2, to: Pos2) -> Selection {
        let mut sel = Selection::fresh();
        sel.press(field, from, HANDLE_RADIUS);
        sel.drag(field, to, None);
        sel.release(field, to, None);
        sel
    }

    /// 空白拖出新框，尺寸读数与矩形同源（同一个换算、同一份夹取）。
    #[test]
    fn a_blank_drag_makes_a_selection_whose_label_matches_its_pixels() {
        let field = main_screen();
        let sel = drag_all_the_way(&field, pos2(100.0, 100.0), pos2(300.0, 250.0));
        assert_eq!(
            sel.stage,
            Stage::Ready,
            "松手后必须停在原地等确认，不许自己落地"
        );
        let rect = sel.rect.expect("拖出来了就该有框");
        assert_eq!(
            (rect.min.x, rect.min.y, rect.max.x, rect.max.y),
            (100.0, 100.0, 300.0, 250.0)
        );
        // 200×150 点，2 倍屏 → 400×300 像素。读数报的是**像素**，不是点
        assert_eq!(sel.size_px(&field), Some((400.0, 300.0)));
    }

    /// 越界一律夹在屏内：拖出去、拖过右缘、拖到屏外抬起，都只能是屏内那块。
    #[test]
    fn a_drag_that_leaves_the_screen_is_clamped_not_lost() {
        let field = main_screen();
        let sel = drag_all_the_way(&field, pos2(1800.0, 1000.0), pos2(5000.0, 5000.0));
        let rect = sel.rect.expect("抬起在屏外也算一次正常松手");
        assert_eq!(
            (rect.max.x, rect.max.y),
            (1920.0, 1080.0),
            "右下一角死死停在屏角"
        );
        assert_eq!(sel.size_px(&field), Some((240.0, 160.0)));
    }

    /// 副屏的**负坐标**没有特殊分支：同一套夹取与换算在那块屏上照样成立。
    #[test]
    fn the_left_screen_with_negative_coordinates_uses_the_same_rules() {
        let field = left_screen_global();
        let sel = drag_all_the_way(&field, pos2(-1900.0, -100.0), pos2(-1700.0, 100.0));
        let rect = sel.rect.expect("负坐标那块屏照样能框");
        assert_eq!((rect.min.x, rect.min.y), (-1900.0, -100.0));
        // 1.0 倍屏：200×200 点 = 200×200 像素，且原点从**那块屏自己的左上角**量起
        assert_eq!(sel.size_px(&field), Some((200.0, 200.0)));
        // 拖出这块屏的边界要夹住（它的顶边在全局 y=-120）
        let out = drag_all_the_way(&field, pos2(-1900.0, -110.0), pos2(-999999.0, -999999.0));
        assert_eq!(
            out.rect.map(|r| (r.min.x, r.min.y)),
            Some((-1920.0, -120.0))
        );
    }

    /// **八个把手各只动该动的那两条边**：右下角跟着走，左上角钉住不动。
    #[test]
    fn a_handle_moves_only_the_edges_it_should() {
        let field = main_screen();
        let base = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        assert_eq!(
            sel.press(&field, pos2(300.0, 200.0), HANDLE_RADIUS),
            Grab::Handle(4)
        );
        sel.drag(&field, pos2(360.0, 260.0), None);
        sel.release(&field, pos2(360.0, 260.0), None);
        assert_eq!(
            sel.rect,
            Some(Rect::from_min_max(pos2(100.0, 100.0), pos2(360.0, 260.0)))
        );

        // 只拖上边：x 不许动
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        assert_eq!(
            sel.press(&field, pos2(200.0, 100.0), HANDLE_RADIUS),
            Grab::Handle(1)
        );
        sel.drag(&field, pos2(233.0, 60.0), None);
        assert_eq!(
            sel.rect,
            Some(Rect::from_min_max(pos2(100.0, 60.0), pos2(300.0, 200.0)))
        );
    }

    /// 框内拖动 = 平移：**尺寸一格不变**，也不许被推出屏外。
    #[test]
    fn dragging_inside_moves_the_box_and_keeps_its_size() {
        let field = main_screen();
        let base = Rect::from_min_max(pos2(1800.0, 1000.0), pos2(1900.0, 1070.0));
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        assert_eq!(
            sel.press(&field, pos2(1850.0, 1030.0), HANDLE_RADIUS),
            Grab::Inside
        );
        sel.drag(&field, pos2(2400.0, 2400.0), None);
        let rect = sel.rect.expect("还在拖");
        assert_eq!(rect.size(), base.size(), "移动不许改尺寸");
        assert_eq!(
            rect.max,
            pos2(1920.0, 1080.0),
            "往屏外推要停在屏角，而不是把框推出可见区"
        );
    }

    /// D-43（用户 2026-11-16 真机报）：框内按住拖动，**按下那一点要一直贴在鼠标下**。
    /// 遮罩每帧调一次 drag，旧写法把锚点记成框的新左上角，第二帧起左上角就粘了鼠标；
    /// 只拖一步的旧用例抓不到，这条专门多帧连拖。夹到屏缘再拖回来，抓取点也不许漂。
    #[test]
    fn moving_inside_keeps_the_pressed_point_under_the_cursor_across_frames() {
        let field = main_screen();
        let base = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        let press_at = pos2(250.0, 180.0);
        let offset = press_at - base.min; // (150, 80)：抓取点相对框左上角的位置
        assert_eq!(sel.press(&field, press_at, HANDLE_RADIUS), Grab::Inside);

        // 连拖三帧（真机就是每帧一步）：每一步框左上角都该等于 鼠标 − 固定偏移
        for to in [pos2(260.0, 190.0), pos2(350.0, 260.0), pos2(400.0, 300.0)] {
            sel.drag(&field, to, None);
            let rect = sel.rect.expect("还在拖");
            assert_eq!(rect.size(), base.size(), "移动不许改尺寸");
            assert_eq!(rect.min, to - offset, "按下那一点必须一直贴在鼠标下");
        }

        // 推到屏缘夹住，再拖回来：绝对位移算法要把抓取点原样还回来，不许漂
        sel.drag(&field, pos2(1900.0, 1060.0), None);
        assert_eq!(sel.rect.unwrap().max, pos2(1920.0, 1080.0), "夹在屏角");
        sel.drag(&field, pos2(400.0, 300.0), None);
        assert_eq!(
            sel.rect.unwrap().min,
            pos2(400.0, 300.0) - offset,
            "从屏缘拖回来，抓取点仍贴在鼠标下"
        );

        assert_eq!(
            sel.release(&field, pos2(400.0, 300.0), None),
            Stage::Ready,
            "从屏缘拖回来，抓取点仍贴在鼠标下"
        );
        assert_eq!(sel.rect.unwrap().min, pos2(400.0, 300.0) - offset);
        assert_eq!(sel.rect.unwrap().size(), base.size());
    }

    /// 一次按下**只落一处判定**：把手优先于框内。反过来的话靠内那一圈把手永远点不到，
    /// 而这个缺陷在无头里就能测出来，不该留到手感走查。
    #[test]
    fn one_press_lands_on_exactly_one_of_the_three_cases() {
        let rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        // 右下角上：是把手 4，不是 Inside
        assert_eq!(
            grab(Some(rect), pos2(300.0, 200.0), HANDLE_RADIUS),
            Grab::Handle(4)
        );
        // 角内一格：仍然是把手（优先级）
        assert_eq!(
            grab(Some(rect), pos2(295.0, 195.0), HANDLE_RADIUS),
            Grab::Handle(4)
        );
        // 框的正中：Inside
        assert_eq!(
            grab(Some(rect), pos2(200.0, 150.0), HANDLE_RADIUS),
            Grab::Inside
        );
        // 框外：Blank
        assert_eq!(
            grab(Some(rect), pos2(400.0, 150.0), HANDLE_RADIUS),
            Grab::Blank
        );
        // 还没有框时任何东西都是 Blank
        assert_eq!(grab(None, pos2(100.0, 100.0), HANDLE_RADIUS), Grab::Blank);
        // 八个把手编号覆盖完整，且两两不同
        let seen: Vec<Grab> = (0..HANDLE_COUNT)
            .map(|i| grab(Some(rect), handle_center(rect, i), HANDLE_RADIUS))
            .collect();
        assert!(seen.iter().all(|g| matches!(g, Grab::Handle(_))));
        let ids: Vec<u8> = seen
            .iter()
            .filter_map(|g| match g {
                Grab::Handle(i) => Some(*i),
                _ => None,
            })
            .collect();
        assert_eq!(ids.len(), HANDLE_COUNT as usize);
        assert!(
            ids.iter().collect::<std::collections::HashSet<_>>().len() == HANDLE_COUNT as usize
        );
    }

    /// **单击认窗这一判只能在 release 之后问**——按下与抬起分属两帧，帧开头那份 `rect`
    /// 早就被按下换成了零尺寸的点。
    ///
    /// 真机读数：悬停高亮是对的（同一处 `candidate`），单击却永远不钉整扇窗。原因就是旧判定
    /// 在抬起那一帧的开头读 `rect.is_some()`，读到的是那个点 ⇒ 一律当成"手上还有框"。
    #[test]
    fn a_single_click_across_two_frames_still_asks_for_the_window_hit() {
        let field = main_screen();
        let at = pos2(1500.0, 300.0);

        let mut sel = Selection::fresh();
        sel.press(&field, at, HANDLE_RADIUS);
        assert!(
            sel.rect.is_some_and(|rect| rect.width() <= 0.0),
            "按下那一帧手上只有一个零尺寸的点"
        );
        sel.release(&field, at, None);
        assert!(sel.settle_tap(999.0), "没拖过就是单击");
        assert!(
            sel.rect.is_none(),
            "release 把这次手势之前的那份值还回来了——本来就没有框"
        );

        // 代码形状：判定必须在 release 之后，且不许再回到"帧开头猜"
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("let tap = next.settle_tap(held as f32);")
                && body.contains("if tap && next.rect.is_none()"),
            "认窗那一下只能在 release 之后判定，且要先过单击收尾那一道"
        );
        assert!(
            !body.contains("let had_box"),
            "不许在帧开头读 rect 来当'手上还有框'"
        );
    }

    /// **快速单击带几像素抖动，仍然必须是单击**（用户 2026-11-23："瞬间松开，结果没选到对应的窗口"）。
    /// 只按位移判的话，"啪"一下挪过 3 点就被当成"拖了一个几像素的小框"：既认不到窗，
    /// 那个小框还留在手上，之后高亮与单击全被"这一轮还没框"这条前提堵死。
    #[test]
    fn a_fast_click_with_a_few_pixels_of_jitter_is_still_a_click() {
        let field = main_screen();
        let at = pos2(900.0, 500.0);
        // 抖了 6 点：超过 CLICK_SLOP(3)，低于 CLICK_TAP_MAX_PT(12)——就是那种"啪"一下
        let jittered = pos2(906.0, 503.0);

        let mut sel = Selection::fresh();
        sel.press(&field, at, HANDLE_RADIUS);
        sel.drag(&field, jittered, None);
        sel.release(&field, jittered, None);
        assert!(
            sel.rect.is_some(),
            "只按位移判就会留下这一块几像素的小框（这正是病根）"
        );
        assert!(
            sel.settle_tap(999.0),
            "收尾判定要把它认成单击，并把小框丢掉"
        );
        assert!(sel.rect.is_none(), "丢掉之后手上没有框，才能去认窗");
        assert_eq!(
            sel.stage,
            Stage::Idle,
            "stage 要跟着回档，不许说\"有一块框\""
        );

        // 反面：真拖出去一大块，收尾不许动它
        let mut dragged = Selection::fresh();
        dragged.press(&field, at, HANDLE_RADIUS);
        dragged.drag(&field, pos2(1400.0, 900.0), None);
        dragged.release(&field, pos2(1400.0, 900.0), None);
        assert!(!dragged.settle_tap(999.0), "拖出来 500×400 点，不是单击");
        assert_eq!(
            dragged.rect.map(|r| (r.width(), r.height())),
            Some((500.0, 400.0)),
            "真选区必须原样留着"
        );

        // 抓把手/挪整框那些不是单击：即使动得很少也不许被收尾判成单击
        let base = Rect::from_min_max(pos2(100.0, 100.0), pos2(400.0, 300.0));
        let mut with_box = Selection::from_rect(&field, base);
        with_box.press(&field, handle_center(base, 4), HANDLE_RADIUS);
        with_box.drag(&field, handle_center(base, 4) + egui::vec2(4.0, 4.0), None);
        with_box.release(&field, handle_center(base, 4) + egui::vec2(4.0, 4.0), None);
        assert!(!with_box.settle_tap(999.0), "那是拖把手改大小，不是单击");
        assert!(
            with_box.rect.is_some_and(|r| r.width() > 0.0),
            "框要跟着改完的尺寸留着"
        );
    }

    /// **单击不许把上一个框弄没**：空白单击是"要鼠标底下那扇窗"（REQ-108），
    /// 不是"取消选中"。真取消走 esc 或那颗按钮（REQ-105）。
    #[test]
    fn a_click_on_blank_keeps_the_previous_box_for_the_window_hit() {
        let field = main_screen();
        let base = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        sel.press(&field, pos2(800.0, 700.0), HANDLE_RADIUS);
        sel.release(&field, pos2(801.0, 701.0), None);
        // 旧框必须原样回来；而且**手上已经有一块真框**时不该再去认窗
        // （生产里那条判据是 `tap && rect.is_none()`，这里把两半都钉住）
        assert_eq!(sel.rect, Some(base), "旧框要原样回来");
        let tap = sel.settle_tap(999.0);
        assert!(
            !tap || sel.rect.is_none(),
            "有真框在手，就不满足\"单击去认窗\"那一判"
        );
    }

    /// 抖一下（超过阈值）就算拖动，不再当单击——两条的边界只有一条常量在管。
    #[test]
    fn crossing_the_slop_turns_a_click_into_a_drag() {
        let field = main_screen();
        let base = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let mut sel = Selection {
            stage: Stage::Ready,
            rect: Some(base),
            ..Selection::default()
        };
        sel.press(&field, pos2(800.0, 700.0), HANDLE_RADIUS);
        sel.drag(&field, pos2(900.0, 800.0), None);
        sel.release(&field, pos2(900.0, 800.0), None);
        assert!(!sel.settle_tap(999.0), "真拖出去一块就不是单击");
        assert_eq!(
            sel.rect,
            Some(Rect::from_min_max(pos2(800.0, 700.0), pos2(900.0, 800.0)))
        );
    }

    /// 认出的那扇窗 → 直接 `Confirmed`，且夹在那块屏内（半屏在屏幕外的窗也截得对）。
    #[test]
    fn a_recognised_window_is_confirmed_and_clamped() {
        let field = main_screen();
        let mut sel = Selection::fresh();
        sel.take_window(
            &field,
            Rect::from_min_max(pos2(1800.0, 1000.0), pos2(4000.0, 4000.0)),
        );
        assert_eq!(sel.stage, Stage::Confirmed);
        assert_eq!(
            sel.rect,
            Some(Rect::from_min_max(
                pos2(1800.0, 1000.0),
                pos2(1920.0, 1080.0)
            ))
        );
    }

    /// 认窗高亮跟着光标走：光标在哪块屏就只亮哪块（用户那句「两块屏上的窗都亮了」的修法）。
    /// 纯函数，喂「全局光标 + 各屏全局矩形」，副屏负偏移那条照样成立。
    #[test]
    fn the_lit_display_is_the_one_containing_the_cursor() {
        let screens = [
            (1_u8, main_screen().bounds),
            (2_u8, left_screen_global().bounds),
        ];
        // 光标在主屏里：亮主屏
        assert_eq!(lit_display(Some(pos2(900.0, 500.0)), &screens), Some(1));
        // 光标在副屏里（负坐标）：亮副屏，不许因为 x 是负的就认不出
        assert_eq!(lit_display(Some(pos2(-1000.0, 300.0)), &screens), Some(2));
        // 问不到光标：None，调用方退回各窗自己的判法（不许因为问不到就永不认窗）
        assert_eq!(lit_display(None, &screens), None);
    }

    /// 光标落在两块屏之间的缝隙里：哪块都不亮（None），不许硬塞给最近的那块。
    #[test]
    fn a_cursor_in_the_gap_between_screens_lights_neither() {
        let screens = [
            (1_u8, Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0))),
            (
                2_u8,
                Rect::from_min_max(pos2(200.0, 0.0), pos2(300.0, 100.0)),
            ),
        ];
        assert_eq!(lit_display(Some(pos2(150.0, 50.0)), &screens), None);
        // 一块屏都没有时同样不认
        assert_eq!(lit_display(Some(pos2(50.0, 50.0)), &[]), None);
    }

    /// 形状核查：认窗高亮必须先问「光标真在这块屏」（`cursor_here`），不许拿本地 (0,0) 去认。
    /// 真机读数：双屏时没鼠标的那扇遮罩也亮窗——它读不到指针退回 (0,0)，认了左上角那扇。
    #[test]
    fn the_window_hover_is_gated_by_the_cursor_being_on_this_screen() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("let hover = if cursor_here"),
            "认窗高亮只在光标真所在的那块屏上做，另一块不许亮"
        );
    }

    /// 取消是**一个出口**（esc、点遮罩外、点「取消」三条都汇到这儿）：框没了、状态是终态。
    #[test]
    fn cancelling_drops_the_box_and_lands_in_one_terminal_state() {
        let field = main_screen();
        let mut sel = drag_all_the_way(&field, pos2(10.0, 10.0), pos2(200.0, 300.0));
        assert_eq!(sel.stage, Stage::Ready);
        sel.cancel();
        assert_eq!(sel.stage, Stage::Cancelled);
        assert!(sel.rect.is_none());
        assert!(sel.size_px(&field).is_none(), "取消了就不该还有尺寸可报");
    }

    /// 没选区时 `confirm` 不许凭空造一个：确认要有东西可裁，否则历史目录里会多一张空气。
    #[test]
    fn confirming_an_empty_selection_does_nothing() {
        let field = main_screen();
        let mut sel = Selection::fresh();
        assert_eq!(sel.confirm(), Stage::Idle);
        assert!(sel.rect.is_none());
        // 取消之后也一样：终态不许被"确认"救回来
        sel.take_window(&field, Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0)));
        sel.cancel();
        assert_eq!(sel.confirm(), Stage::Cancelled);
    }

    /// **点→像素只有一处换算**（REQ-104 的判据形状）：尺寸、裁剪、以及"这块屏能不能算"
    /// 都走同一个函数。这里锁住"2 倍屏裁出的像素是点框的两倍"与"零尺寸屏不猜 1.0"。
    #[test]
    fn the_point_to_pixel_conversion_happens_once_and_refuses_to_guess() {
        let field = main_screen();
        assert_eq!(field.scale(), Some(2.0));
        let px = field
            .to_pixels(Rect::from_min_max(pos2(100.0, 200.0), pos2(300.0, 400.0)))
            .expect("换算得出");
        assert_eq!((px.x, px.y, px.w, px.h), (200.0, 400.0, 400.0, 400.0));

        // 零宽/零高的屏：不许把 scale 默认成 1.0（那是"看着 1:1 像普遍规律"的老错）
        assert_eq!(
            Field::new(
                Rect::from_min_max(pos2(0.0, 0.0), pos2(0.0, 0.0)),
                vec2(0.0, 0.0)
            )
            .scale(),
            None
        );
        // 横纵比例不一致（旋转/非等比）也判"不可信"，不挑一个轴用
        assert_eq!(
            Field::new(
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 1000.0)),
                vec2(2000.0, 1000.0)
            )
            .scale(),
            None
        );
    }

    /// 动作条：**放不下就翻到上方，两侧都不许压住选区**（REQ-103 那条断言）；
    /// 水平**靠右**（右缘贴选区右缘，用户 2026-11-19 裁定由居中改来），比选区宽时夹回屏内。
    #[test]
    fn the_action_bar_flips_above_when_it_would_not_fit_below() {
        let field = main_screen();
        let bar = vec2(240.0, 34.0);
        let high = Rect::from_min_max(pos2(100.0, 100.0), pos2(400.0, 200.0));
        assert_eq!(bar::side(high, bar, field.bounds), bar::BarSide::Below);
        let rect = bar::rect(high, bar, bar::BarSide::Below, field.bounds);
        assert_eq!(rect.min.y, high.max.y + GAP, "紧贴选区下方");
        assert!(!rect.intersects(high), "下方那一档不许压住选区");
        assert_eq!(rect.max.x, high.max.x, "右缘贴选区右缘（靠右，不再居中）");

        let low = Rect::from_min_max(pos2(100.0, 900.0), pos2(400.0, 1070.0));
        assert_eq!(
            bar::side(low, bar, field.bounds),
            bar::BarSide::Above,
            "下面放不下就翻上去"
        );
        let flipped = bar::rect(low, bar, bar::BarSide::Above, field.bounds);
        assert_eq!(flipped.max.y, low.min.y - GAP);
        assert!(!flipped.intersects(low), "翻上去那一档同样不许压住选区");
        assert_eq!(flipped.max.x, low.max.x, "翻上去也照样靠右");

        // 选区紧贴屏左缘、药丸比它宽得多：左缘夹在屏内，不许跑到屏外点不到
        let left_edge = Rect::from_min_max(pos2(0.0, 100.0), pos2(60.0, 200.0));
        let clamped = bar::rect(left_edge, bar, bar::BarSide::Below, field.bounds);
        assert_eq!(clamped.min.x, field.bounds.min.x, "左缘不许探出屏");
        assert!(clamped.max.x <= field.bounds.max.x, "整颗药丸都要在屏内");
    }
    /// **药丸宽按内容定**：颗数读 BAR_ICONS（加颗这里跟着长）+ 颗间缝 + 两端留白。
    /// 锁住"不再写死 300"这条纪律；也锁住两次改判后的分工：
    /// **尺寸读数**与**属性下拉都不在第一颗里**——前者贴在选区左上角
    /// （`the_size_readout_sits_at_the_crops_top_left_corner` 钉位置），后者全在第二颗
    /// （用户 2026-11-23 那句"所有的在第一个药丸中选择的属性都移除放入下方展开的第二个药丸"）。
    #[test]
    fn the_bar_width_hugs_its_content() {
        let n = BAR_ICONS.len() as f32;
        let icons_only = 2.0 * bar::SIDE_PAD + n * ICON_W + (n - 1.0) * bar::BTN_GAP;
        assert_eq!(
            bar_width(),
            icons_only,
            "药丸只由线稿颗与缝构成：不跟着选区宽、不跟着读数、也没有属性下拉"
        );
        assert_ne!(
            bar_width(),
            300.0,
            "宽是按内容算出来的，不是先前写死的 300（颗数多了它会跟着长）"
        );
        // 属性一颗也不占第一颗的宽：任何工具选中，主药丸都是这一个宽。
        for tool in [
            Tool::Select,
            Tool::Rect,
            Tool::Arrow,
            Tool::Line,
            Tool::Pencil,
            Tool::Number,
            Tool::Text,
            Tool::Mosaic,
            Tool::Eraser,
        ] {
            let field = main_screen();
            let sel = Selection::from_rect(
                &field,
                Rect::from_min_max(pos2(100.0, 100.0), pos2(400.0, 300.0)),
            );
            let (main, _, _) = bars_of(&sel, &field, tool_props(tool), None).expect("有框就有药丸");
            assert_eq!(
                main.width(),
                bar_width(),
                "{tool:?} 选中时主药丸宽度不许变——属性都在第二颗里"
            );
        }
    }

    /// 药丸宽**不随选区宽变**：窄框与宽框配同一颗药丸、都以选区右缘对齐、都不压选区。
    #[test]
    fn the_bar_width_does_not_follow_the_selection() {
        let field = main_screen();
        let narrow = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(100.0, 100.0), pos2(140.0, 140.0)),
        );
        let wide = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(100.0, 100.0), pos2(900.0, 500.0)),
        );
        let a = bars_of(&narrow, &field, NO_PROPS, None)
            .expect("有框就有药丸")
            .0;
        let b = bars_of(&wide, &field, NO_PROPS, None)
            .expect("有框就有药丸")
            .0;
        assert_eq!(a.width(), b.width(), "窄框宽框配同一颗药丸");
        assert_eq!(a.width(), bar_width());
        // 水平靠右（2026-11-19 由居中改来）：右缘贴选区右缘；
        // 药丸比选区宽又会探出屏左缘时夹回屏内——夹住那一档右缘就让开锚点，是保护不是回归。
        assert_eq!(b.max.x, wide.rect.unwrap().max.x, "框够宽时右缘贴选区右缘");
        assert_eq!(a.min.x, field.bounds.min.x, "窄框靠左缘：整颗夹在屏内");
        assert_eq!(a.max.x, bar_width(), "夹住后从屏左缘起算");
        assert!(!a.intersects(narrow.rect.unwrap()) && !b.intersects(wide.rect.unwrap()));
    }

    /// **形状核查：那一行留白 + 居中，不再齐平顶格。** 锁住用户那句"排列好丑"的修法：
    /// Area 原点左移 SIDE_PAD、颗间 BTN_GAP、整行在 BAR_H 里 Align::Center 垂直居中。
    #[test]
    fn the_bar_row_is_inset_padded_and_centered() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains(".fixed_pos(bar.min + egui::vec2(bar::SIDE_PAD, 0.0))"),
            "那一行从药丸左缘往里 SIDE_PAD 起摆，不再齐平左缘"
        );
        assert!(
            body.contains("ui.spacing_mut().item_spacing.x = bar::BTN_GAP;"),
            "颗间缝读共用件 BTN_GAP，不用默认间距"
        );
        assert!(
            body.contains("egui::Layout::left_to_right(egui::Align::Center)"),
            "整行在行高里垂直居中，不再贴着药丸顶"
        );
        assert!(
            body.contains("bar.width() - 2.0 * bar::SIDE_PAD"),
            "行宽 = 药丸宽减两端留白，恰好贴合"
        );
    }

    /// **按下落在药丸上，不许当成"在空白处起一个新框"。**
    ///
    /// 分两步钉住。第一步是几何：药丸按定义就在选区外面（缝 3 点），所以那一点对状态机
    /// 来说是 `Grab::Blank`——照旧写法走一遍 `press`，旧框会被换成一个零尺寸的点，药丸下一帧
    /// 就没了位置，那颗按钮再也收不到完整的按下—抬起（真机读数：点了对勾什么都不钉）。
    /// 第二步是代码形状：鼠标那一段必须先问 `on_bar`，抬起也必须只认"真的拖过"的那次。
    #[test]
    fn a_press_on_the_bar_is_not_a_selection_gesture() {
        let field = main_screen();
        let box_rect = Rect::from_min_max(pos2(600.0, 300.0), pos2(900.0, 500.0));
        let sel = Selection::from_rect(&field, box_rect);
        let bar = bars_of(&sel, &field, NO_PROPS, None)
            .expect("有框就该有药丸")
            .0;
        assert_eq!(bar.min.y, box_rect.max.y + GAP, "药丸浮在选区下方 3 点");
        assert!(!bar.intersects(box_rect), "药丸不许压住选区");

        // 反面写法照走一遍：那一下会被判成"空白处按下"，旧框当场被顶掉
        let mut naive = sel;
        let grab = naive.press(&field, bar.center(), HANDLE_RADIUS);
        assert_eq!(grab, Grab::Blank, "药丸那一点在选区外，状态机眼里就是空白");
        assert!(
            naive.rect.is_some_and(|r| r.width() <= 0.0),
            "这一条是在记录那个陷阱：不加护栏，旧框就是会被换成一个点"
        );

        // 代码形状：护栏必须在
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("if pressed && !on_bar"),
            "落在药丸上的那一下不许进状态机"
        );
        assert!(
            body.contains("if released && next.dragging"),
            "没真的拖过的抬起不许把 previous 那份旧值当结果还回来"
        );
        assert!(
            body.contains("let on_bar = bars_now.is_some_and"),
            "按下落点的判定与绘制必须读同一块矩形"
        );
        assert!(
            body.contains("style.is_some_and(|second| second.contains(here))"),
            "第二颗样式药丸也纳入护栏：从色块上按下不许在底下的画布起一笔"
        );
    }

    /// **形状核查：药丸的底色画在药丸那一块，不许画到屏幕角上。**
    ///
    /// `egui::Area` 里的 painter 用的是**全局**坐标，`fixed_pos` 只管排版不管画笔。
    /// 这一条先前写成 `Rect::from_min_size(Pos2::ZERO, bar.size())`，真机逐点量到的是：
    /// 选区下方那一块仍是画面色（132），而屏幕左上角 (0,0) 起 300×34 多出一块暗档（36）——
    /// 也就是"三颗线稿浮在画面上、底色跑到角上"。注释里讨论过反面写法不算，只看代码行。
    #[test]
    fn the_bar_background_is_painted_on_the_bar_itself() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let from = body
            .find("ice-selection.bar")
            .expect("药丸那一块得有个出处");
        let fill = &body[from..];
        let fill = &fill[..fill.find("allocate_ui_with_layout").unwrap_or(fill.len())];
        assert!(fill.contains("rect_filled("), "底色那一笔就在这个块里");
        assert!(
            !fill.contains("Pos2::ZERO"),
            "底色不许用原点算：Area 的 painter 是全局坐标，原点=屏幕左上角"
        );
    }

    /// **形状核查：推进槽里的那一刻，必须点名叫主窗那一扇视口。**
    ///
    /// 子窗闭包里 `ctx.request_repaint()` 走的是"当前视口 id"，只会重画遮罩自己。
    /// 真机上"esc 按了选区没了遮罩还在""对勾点了什么都不钉"就是这个形状——意图已经在槽里，
    /// 主窗一次都没醒。所以三个出口都只能调 `wake_root`，一处不许漏，也不许多（拖动与悬停
    /// 每帧都在变，那些不许把主窗叫醒，D-31~D-35 那一族）。
    #[test]
    fn every_intent_outlet_wakes_the_root_viewport() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert_eq!(
            body.matches("wake_root(&root)").count(),
            4,
            "esc/回车、按下时亮窗直选、单击认窗、药丸确认四颗——推意图的出口一个不多一个不少；工具颗只改本地态，不推意图"
        );
        assert!(
            !body.contains("root.request_repaint()"),
            "拿主窗的 ctx 调 request_repaint 只会叫醒当前这一扇子窗，是个假动作"
        );
        assert_eq!(
            body.matches("queue.push").count() + body.matches("queue.extend").count(),
            4,
            "推意图的地方每处都得配一次 wake_root，加了新出口要先改这条断言"
        );
    }

    /// **D-42：新一轮截图必须读到空白选区。**
    ///
    /// 临时态不随遮罩关窗而清：确认那一支只把阶段推到 Confirmed，框还留在格子里。
    /// 用户 2026-11-10 原话「下次我打开还有上次的选框」。拿真存储走一遍读法：
    /// 同轮还在（拖动时每帧读写靠它），换轮空白，换屏也不许借。
    #[test]
    fn a_new_capture_round_reads_a_blank_selection() {
        let mut map = egui::util::IdTypeMap::default();
        let field = main_screen();
        let old = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0)),
        );
        map.insert_temp(sel_key(1), (10_u64, old));

        let same = load_selection(&map, 1, 10);
        assert_eq!(same.rect, old.rect, "同一轮里框要一直在，不然拖动每帧都丢");

        let fresh = load_selection(&map, 1, 11);
        assert!(fresh.rect.is_none(), "新一轮不许带着上一轮的框");
        assert_eq!(fresh.stage, Stage::Idle);

        let other = load_selection(&map, 2, 10);
        assert!(other.rect.is_none(), "另一块屏更不许借这一扇的框");
    }

    /// 形状核查：写回那一格必须盖上这一轮的轮号，读法必须过 `load_selection`。
    /// 两处各写一份迟早分岔——D-42 正是"读的时候没问轮号"分出来的。
    #[test]
    fn the_selection_slot_is_stamped_with_the_round_it_belongs_to() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("insert_temp(sel_key(display), (frozen_id, next))"),
            "写回那一格要带上轮号"
        );
        assert!(
            body.contains("data(|d| load_selection(d, display, frozen_id))"),
            "帧里的读法必须走那一个函数"
        );
    }

    /// 形状核查：选中框那一圈必须读**落墨盒** `ink_box`，不许退回纯几何 `bbox`。
    /// 涂抹式马赛克的几何只剩笔迹中线（量过：240×200 层里涂一条，墨占 x 24..215 · y 96..119，
    /// 纯几何盒是 x 30..200 · y 100..100），画 `bbox` 就是那根压在带子正中的细线——用户以为没选中。
    /// 撤销重映射仍吃 `bbox`（那个是纯几何，掺笔宽会让改一档粗细把擦除缺口吹大），两套各有读者，
    /// 所以这一格钉的是"框这边只许有一个读者"。
    #[test]
    fn the_selection_frame_is_drawn_around_the_ink_not_the_centerline() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("let (bx0, by0, bx1, by1) = obj.ink_box();"),
            "选中框必须画落墨盒"
        );
        assert!(
            !body.contains("obj.bbox()"),
            "选中框里再出现 obj.bbox() 就是把纯几何盒当墨盒用（第二套几何）"
        );
    }

    /// 形状核查：遮罩窗必须透明底，根除按 F1 那一瞬白屏（用户 2026-11-13 真机复报）。
    /// deferred 子视口没有 eframe 只给根窗那层"建窗先藏、画完再露"的防白闪，不透明窗默认
    /// 原生底是白，窗先露而第一帧冻结图还没盖上那一小段就是白。透明底让那一小段透出桌面而非白。
    #[test]
    fn the_mask_window_keeps_a_transparent_backing_to_kill_the_white_flash() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains(".with_transparent(true)"),
            "遮罩窗必须透明底，否则按 F1 那一瞬白屏会长回来"
        );
        assert!(
            !body.contains(".with_transparent(false)"),
            "遮罩窗不许回到不透明底——那正是白屏的来源"
        );
    }

    /// **标注对象列表按 (屏, 轮号) 存取**：同轮同一份（遮罩画的与主窗裁的是同一张），
    /// 换轮全新空列表（D-42 同形），换屏不借。拿真存储走一遍，不抄读法。
    #[test]
    fn the_annotation_objects_is_per_screen_and_per_round() {
        let ctx = egui::Context::default();
        let a = annotation_objects(&ctx, 1, 10);
        a.lock().unwrap().push(AnnoObject {
            shape: Shape::Line {
                a: (0.0, 0.0),
                b: (10.0, 10.0),
                width: 2.0,
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
            erased: Vec::new(),
        });
        let same = annotation_objects(&ctx, 1, 10);
        assert!(
            std::sync::Arc::ptr_eq(&a, &same),
            "同轮必须取到同一份：主窗确认时裁的就是遮罩画的那张"
        );
        assert!(same.lock().unwrap().revision > 0);
        let fresh = annotation_objects(&ctx, 1, 11);
        assert!(!std::sync::Arc::ptr_eq(&a, &fresh), "换轮换一份新对象列表");
        assert_eq!(fresh.lock().unwrap().revision, 0, "新列表必须一件没有");
        let other = annotation_objects(&ctx, 2, 10);
        assert_eq!(
            other.lock().unwrap().revision,
            0,
            "另一块屏不许借这一扇的列表"
        );
    }

    /// 工具态同样按轮号作废：新一轮不许带着上一轮激活的工具。
    #[test]
    fn tool_state_reads_blank_on_a_new_round() {
        let mut map = egui::util::IdTypeMap::default();
        let ts = ToolState {
            tool: Some(Tool::Rect),
            ..Default::default()
        };
        map.insert_temp(tool_key(1), (10_u64, ts));
        assert_eq!(load_tool_state(&map, 1, 10).tool, Some(Tool::Rect));
        assert_eq!(load_tool_state(&map, 1, 11).tool, None, "换轮读空白");
        assert_eq!(load_tool_state(&map, 2, 10).tool, None, "换屏不借");
    }

    /// **D-46 锁死：下拉那层暗色 visuals 只许套在 scope 里，不许漏到全局。**
    /// `ui.set_visuals` 看着是 Ui 的方法，实则 Ui Deref 到 Context，调的是全局
    /// `Context::set_visuals`——scope 拦不住，亮色主界面随后整排按钮字发白（真机像素
    /// 量到字 238 对底 247）。这里走 `visuals_mut`（clone-on-write）真隔离：scope 内读到
    /// 暗墨、scope 外与全局样式都保持原墨。
    #[test]
    fn the_dropdown_dark_visuals_stay_inside_their_scope() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        let before = ctx
            .style_of(egui::Theme::Light)
            .visuals
            .widgets
            .inactive
            .fg_stroke
            .color;
        let mut inside = None;
        let mut after = None;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.scope(|ui| {
                let mut dark = ui.visuals().clone();
                dark.widgets.inactive.fg_stroke =
                    egui::Stroke::new(1.0, egui::Color32::from_gray(235));
                *ui.visuals_mut() = dark;
                inside = Some(ui.visuals().widgets.inactive.fg_stroke.color);
            });
            after = Some(ui.visuals().widgets.inactive.fg_stroke.color);
        });
        output.drop_without_applying_deltas();
        assert_eq!(
            inside,
            Some(egui::Color32::from_gray(235)),
            "scope 内那两颗下拉要读到暗底浅字"
        );
        assert_eq!(after, Some(before), "scope 外不许被带偏");
        assert_eq!(
            ctx.style_of(egui::Theme::Light)
                .visuals
                .widgets
                .inactive
                .fg_stroke
                .color,
            before,
            "全局亮色样式的文字墨色不许被 scope 改写（D-46 的真病因）"
        );
    }

    /// **形状核查：粗细 / 色板落层与预览同源读运行态档位**（REQ-003）。
    /// 实现段里不许再出现写死的中档 / 红色字面量——那正是"换档换色不生效"的旧写法；
    /// 两颗下拉的 id 与读 `ts` 档位的出处都得在。
    #[test]
    fn thickness_and_color_read_the_live_tier_everywhere() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        for lit in [
            "THICKNESS[1]",
            "PALETTE[0]",
            "BADGE_RADIUS[1]",
            "TEXT_SIZE[1]",
        ] {
            assert!(
                !body.contains(lit),
                "实现段不许写死档位字面量 {lit}：落层与预览都得读 ts 的档"
            );
        }
        assert!(
            body.contains("THICKNESS[ts.cur().thickness_idx]")
                && body.contains("PALETTE[ts.cur().color_idx]"),
            "落层 / 预览 / 序号 / 文字都读运行态档位"
        );
        assert!(
            body.contains("BADGE_RADIUS[ts.cur().thickness_idx]")
                && body.contains("TEXT_SIZE[ts.cur().thickness_idx]"),
            "序号半径与文字字号也随粗细档走"
        );
        assert!(
            body.contains("ice-selection.thickness") && body.contains("ice-selection.color"),
            "药丸里得有粗细与色板两颗下拉"
        );
        // REQ-004（本包改判）：读数从中文档名换成**数字 + 色块**。档位值的出处仍只有
        // annotate 那一份常量，但遮罩里不许再拿档名当呈现——那正是用户要换掉的东西。
        assert!(
            body.contains("thickness_label(cur.thickness_idx)") && body.contains("color_swatch("),
            "粗细给数字、颜色给色块；两处都读同一份 `cur`（第二颗显示的就是它写回的那份）"
        );
        for name in ["THICKNESS_NAMES", "PALETTE_NAMES"] {
            assert!(
                !body.contains(name),
                "遮罩实现段不许再出现档位名常量 {name}：档名当读数是被改掉的那一版"
            );
        }
        assert!(
            body.contains("if pressed && !on_bar && !ui.ctx().is_pointer_over_egui()"),
            "工具按下要避开浮层：从下拉里选色不许在菜单底下的画布上点出一笔"
        );
    }

    /// CHG-017 REQ-001（用户 2026-11-23 改判到 v0.3）：**属性全部在第二颗**，第一颗不再挂任何属性下拉。
    /// 第二颗显示哪几项＝这件工具的落墨**真有读者**的那几项：四件线工具三项、序号/文字两项、
    /// 马赛克与橡皮只有大小、鼠标跟着选中那一件走（没选中就没有这一颗）。
    #[test]
    fn the_second_pill_holds_every_property_the_tool_actually_reads() {
        let cases: [(Tool, &[Prop]); 9] = [
            (Tool::Rect, LINE_PROPS),
            (Tool::Arrow, LINE_PROPS),
            (Tool::Line, LINE_PROPS),
            (Tool::Pencil, LINE_PROPS),
            (Tool::Number, INK_PROPS),
            (Tool::Text, INK_PROPS),
            (Tool::Mosaic, SIZE_PROPS),
            (Tool::Eraser, SIZE_PROPS),
            (Tool::Select, NO_PROPS),
        ];
        for (tool, want) in cases {
            assert_eq!(tool_props(tool), want, "{tool:?} 的属性表不是这一张");
            assert_eq!(
                style_bar(tool_props(tool)).is_some(),
                !want.is_empty(),
                "{tool:?} 第二颗的有无必须与属性表同一个判据（不许有无与宽各判一次）"
            );
        }
        // 没有读者就不许挂：橡皮与马赛克的落墨里根本没有颜色
        // （`Shape::Mosaic` 无 color 字段，橡皮只是擦痕）——用户 2026-11-23 抓到的那一句
        for tool in [Tool::Mosaic, Tool::Eraser] {
            assert!(
                !tool_props(tool).contains(&Prop::Color),
                "{tool:?} 不许挂颜色那颗：它的落墨没有颜色的读者"
            );
        }
        // 线样式只有四件线工具吃得动（`Shape::Serial`/`Text`/`Mosaic` 都没有 style 字段）
        for tool in [
            Tool::Number,
            Tool::Text,
            Tool::Mosaic,
            Tool::Eraser,
            Tool::Select,
        ] {
            assert!(
                !tool_props(tool).contains(&Prop::LineStyle),
                "{tool:?} 没有线样式这个读者，不许挂示例线"
            );
        }
        // D-52 改判（用户 2026-11-30）：第二颗归谁只看"有没有选中那一件"，与手上是哪件工具无关。
        // 原话三条：工具本身无属性（选中的属性是"赋予"下一笔）、构建完成后对象的属性是独立的、
        // 选中已存在那件时属性就应该是当前对象的属性。
        assert_eq!(
            pill_target(Some(Tool::Pencil), Some(3)),
            Some(Pill::Object(3)),
            "选中了就跟着那一件走"
        );
        assert_eq!(
            pill_target(Some(Tool::Select), Some(0)),
            Some(Pill::Object(0)),
            "鼠标选中同一样：说的是那一件对象"
        );
        assert_eq!(
            pill_target(Some(Tool::Line), None),
            Some(Pill::Assign(Tool::Line)),
            "没选中时才是下一笔的赋予档"
        );
        // 鼠标不下笔 ⇒ 没有赋予档；选区态也没有
        assert_eq!(
            pill_target(Some(Tool::Select), None),
            None,
            "鼠标没选中对象时不许出现一颗没人读的属性药丸"
        );
        assert_eq!(
            pill_target(None, None),
            None,
            "选区态没有工具、也没有选中，就没有属性可设"
        );

        // 内容跟着那一件对象自己的读者走：选中一件序号 ⇒ 只给"大小＋颜色"，不给示例线
        let serials = objects_with(Shape::Serial {
            center: (1.0, 1.0),
            radius: BADGE_RADIUS[1],
            number: 1,
            color: PALETTE[2],
        });
        assert_eq!(
            pill_content(&serials, pill_target(Some(Tool::Select), Some(0))),
            INK_PROPS,
            "选中序号不给示例线——它没有这个读者"
        );
        assert_eq!(
            pill_content(&serials, pill_target(Some(Tool::Line), Some(0))),
            INK_PROPS,
            "手上是直线也一样：那颗说的是选中的那一件序号"
        );
        let lines = objects_with(Shape::Line {
            a: (0.0, 0.0),
            b: (9.0, 0.0),
            width: THICKNESS[2],
            color: PALETTE[3],
            style: LineStyle::Dashed,
        });
        assert_eq!(
            pill_content(&lines, pill_target(Some(Tool::Select), Some(0))),
            LINE_PROPS,
            "选中一件线类，第二颗就给线类那三项"
        );
        // 下标越界（对象被撤销掉了）⇒ 不给项，那颗不出现，不许 panic
        assert_eq!(
            pill_content(&lines, pill_target(Some(Tool::Select), Some(7))),
            NO_PROPS
        );

        // 表内不许有重复项：同一颗下拉画两遍会撞同一个 id，两处弹层互相盖
        for (tool, want) in cases {
            for p in want {
                assert_eq!(
                    want.iter().filter(|q| **q == *p).count(),
                    1,
                    "{tool:?} 的属性表里有重复项"
                );
            }
        }

        // 属性控件只许出现在第二颗那一个 Area 里：定义一处＋那一处调用，共两次
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert_eq!(
            body.matches("style_dropdowns(").count(),
            2,
            "主药丸里那一处属性控件已经搬走，不许再挂回来"
        );

        // 第一颗不再随手上的工具变宽；两颗的宽差＝线样式那颗＋它外面那条缝
        let field = main_screen();
        let sel = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(100.0, 100.0), pos2(400.0, 300.0)),
        );
        let (arrow_bar, arrow_second, _) =
            bars_of(&sel, &field, tool_props(Tool::Arrow), None).expect("有框就有药丸");
        let (text_bar, text_second, _) =
            bars_of(&sel, &field, tool_props(Tool::Text), None).expect("有框就有药丸");
        assert_eq!(
            arrow_bar.width(),
            text_bar.width(),
            "第一颗只剩工具与确认三颗，与手上是哪件工具无关"
        );
        let arrow_second = arrow_second.expect("箭头该有第二颗");
        let text_second = text_second.expect("文字现在也该有第二颗");
        assert_eq!(
            arrow_second.width() - text_second.width(),
            STYLE_OPT_W + bar::BTN_GAP,
            "箭头比文字多的就是线样式那一颗与它外面那条缝"
        );
    }

    /// CHG-017 REQ-001：**两颗作为一个整体翻**，任何一侧都不许压住选区或彼此。
    /// 第二颗永远排在主药丸的外侧，右缘与主药丸同一条线；贴屏边时整块夹回屏内。
    #[test]
    fn the_two_pills_flip_as_one_unit_and_never_cover_the_crop() {
        let field = main_screen();
        let bottom = field.bounds.max.y;
        // 选区贴着屏幕下缘：下方连一颗都放不下多少 → 两颗一起翻到选区上方
        let low = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(200.0, bottom - 220.0), pos2(700.0, bottom - 20.0)),
        );
        let (main, second, _) =
            bars_of(&low, &field, tool_props(Tool::Rect), None).expect("有框就有药丸");
        let second = second.expect("画框该有第二颗");
        let crop = low.rect.expect("测试里选区是有效的");
        assert!(
            main.max.y <= crop.min.y - GAP + 0.001,
            "翻上去了：主药丸整块在选区上方"
        );
        assert!(
            second.max.y <= main.min.y - GAP + 0.001,
            "第二颗排在主药丸更外侧，中间隔着一条 GAP 缝"
        );
        assert!(
            field.bounds.contains_rect(second),
            "第二颗整块在屏内：{:?} 对 {:?}",
            second,
            field.bounds
        );
        assert_eq!(
            second.max.x, main.max.x,
            "两颗右缘同一条线（都贴选区右缘那一侧）"
        );

        // 选区靠上：下方放得下两颗，顺序是选区→主药丸→第二颗，两块互不相交
        let high = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(200.0, 60.0), pos2(700.0, 260.0)),
        );
        let (main, second, _) =
            bars_of(&high, &field, tool_props(Tool::Line), None).expect("有框就有药丸");
        let second = second.expect("直线该有第二颗");
        let crop = high.rect.expect("测试里选区是有效的");
        assert!(main.min.y >= crop.max.y + GAP, "主药丸在选区下方 3 点");
        assert!(
            second.min.y >= main.max.y + GAP,
            "第二颗在主药丸下方再隔 3 点"
        );
        assert!(!second.intersects(crop), "第二颗不许压住选区");
        assert!(!second.intersects(main), "两颗不许互相压住");

        // 没有第二颗的那种情况（选区态）：翻转判据不计它，主药丸那一行**待在原来的高度上**
        let (plain_main, plain_second, _) =
            bars_of(&high, &field, NO_PROPS, None).expect("有框就有药丸");
        assert!(
            plain_second.is_none(),
            "没选工具就没有属性，也不许为不存在的第二颗占位"
        );
        assert_eq!(
            plain_main.min.y, main.min.y,
            "没有第二颗时那一行不许被它的判据挪高"
        );
        assert_eq!(plain_main.max.y, main.max.y, "行高同源");
    }

    /// **形状核查（V-006）：第二颗写的、落墨读的、示例画的必须是同一格同一个函数**。
    /// 落墨若还写死实线，样式就成了"点了没用的读数"；示例线若另画一套，就会"示例虚、落墨实"。
    #[test]
    fn the_style_pill_writes_the_slot_the_ink_reads() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("let style = ts.cur().line_style;"),
            "落墨读当前工具那一格的线样式，不再写死实线"
        );
        assert!(
            !body.contains("let style = LineStyle::Solid;"),
            "写死实线是被这一笔替掉的那一版"
        );
        assert!(
            body.contains("ice-selection.style-bar") && body.contains("bar::style_bar_rect("),
            "第二颗要有自己的 Area 与定位函数（定位在 bar.rs 共用件里）"
        );
        let tight: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            tight.contains("bar::props_width(props.iter().copied().map(Prop::slot_width)"),
            "第二颗按内容定宽：宽度吃的就是绘制那同一个迭代器，槽宽只在 `Prop::slot_width` 一处给"
        );
        assert!(
            !body.contains("OPT_W + OPT_W") && !body.contains("STYLE_OPT_W + OPT_W"),
            "不许再把几颗的宽手相加——项数按工具变，写死的和迟早少一项"
        );
        assert!(
            body.contains("stroke_by_style(painter, ts.anchor, here, style, w, stroke)"),
            "拖动预览走与落墨同一条切段函数（不许预览一套、落墨一套）"
        );
        assert!(
            body.contains("dash_segments((a.x, a.y), (b.x, b.y), style, width)"),
            "示例线与落墨共用 annotate::dash_segments 这一个切段函数"
        );
        assert!(
            body.contains("ol.restyle(sel, width, PALETTE[color_idx], line_style)"),
            "选中态改样式走 CHG-016 那条一次＝一条撤销的路，线样式由上游决定给不给"
        );
        assert!(
            crate::system::tight_lines(include_str!("selection.rs")).contains(
                "restyle_line_style(props.contains(&Prop::LineStyle),working.line_style,"
            ),
            "上游必须过这道判定：这一帧没有线样式控件的那一件不许被顺手改回实线"
        );
        // 下拉与第二颗**汇到一处判**：restyle_selected 只允许一个调用点（加定义本身两处出现）
        assert_eq!(
            body.matches("restyle_selected(").count(),
            2,
            "改样式只判一次：定义 1 处 ＋ 调用 1 处，两处各写迟早分岔"
        );
    }

    /// 整屏那种截法（选区顶到屏上缘、又贴屏下缘）：**外侧两边都放不下，两颗收进选区以内**，
    /// 第二颗排在主药丸上面（用户 2026-11-19 定的口径："往截图框里面放，刚好翻过来"）。
    /// 外侧还放得下时一律不往里收——普通截法不许被这一档牵连。
    #[test]
    fn the_pills_go_inside_the_crop_when_neither_side_fits() {
        let field = main_screen();
        let full = Selection::from_rect(&field, field.bounds);
        let (main, second, _) =
            bars_of(&full, &field, tool_props(Tool::Rect), None).expect("整屏也有药丸");
        let second = second.expect("画框该有第二颗");
        let crop = full.rect.expect("整屏选区有效");
        assert!(field.bounds.contains_rect(main), "主药丸不许探出屏");
        assert!(field.bounds.contains_rect(second), "第二颗不许探出屏");
        assert!(crop.contains_rect(main), "外侧放不下 ⇒ 主药丸收进选区以内");
        assert!(crop.contains_rect(second), "第二颗也在选区以内");
        assert_eq!(main.max.y, crop.max.y - GAP, "贴着选区下缘内侧一条缝");
        assert!(
            second.max.y <= main.min.y - GAP + 0.001,
            "第二颗翻到主药丸上面去（更靠选区里侧）"
        );
        assert_eq!(second.max.x, main.max.x, "两颗右缘同一条线");
        assert!(!second.intersects(main), "两颗不许重叠");

        // 反面：外侧还够，就不许往里收
        let small = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(200.0, 60.0), pos2(700.0, 260.0)),
        );
        let (small_main, _, _) =
            bars_of(&small, &field, tool_props(Tool::Rect), None).expect("有框就有药丸");
        assert!(
            small_main.min.y > 260.0 + GAP - 0.001,
            "这格下方外侧放得下，仍应在选区下方外侧，不许跑到框里去"
        );
    }

    /// 滚轮扩缩：**一格＝宽高各 1 像素，固定点只有中心**（用户 2026-11-19 两次口径叠起来——
    /// "就以选框中心为固定点扩大，不接受别的点位"＋"放大太快了，横纵都是一个像素点一个像素点放大"）。
    /// 步长、中心、往返、下限、贴边夹取、接线取的是哪个量，各钉一条。
    #[test]
    fn the_wheel_resizes_around_the_crop_center_only() {
        let field = main_screen();
        let rect = Rect::from_min_max(pos2(400.0, 300.0), pos2(800.0, 500.0));
        let px = field.to_pixels(rect).expect("这台拿得到像素");
        // 一格＝1 个像素，横纵一起动（不是百分比）
        assert_eq!(
            wheel_step_px((px.w, px.h), 1.0),
            (px.w + 1.0, px.h + 1.0),
            "鼠标滚一格只该长 1 个像素"
        );
        assert_eq!(
            wheel_step_px((px.w, px.h), 3.0),
            (px.w + 3.0, px.h + 3.0),
            "同一帧滚三格就是 3 个像素，线性不放大"
        );
        assert_eq!(
            wheel_step_px((px.w, px.h), -1.0),
            (px.w - 1.0, px.h - 1.0),
            "向下滚是缩小，同样一格 1 像素"
        );
        // 中心必须是固定点：放大一格后中心不许漂
        let center = rect.center();
        let (w, h) = wheel_step_px((px.w, px.h), 1.0);
        let grown = resize_keep_center(rect, w, h, field);
        let drift = (grown.center() - center).length();
        assert!(drift < 0.02, "中心是固定点，漂了 {drift}");
        // 往回要一格就回到原尺寸（同一支函数往返，不积累误差）
        let back = resize_keep_center(grown, px.w, px.h, field);
        assert!(
            (back.width() - rect.width()).abs() < 0.05
                && (back.height() - rect.height()).abs() < 0.05,
            "往返该回原位：{:?} 对 {:?}",
            back,
            rect
        );
        // 下限：一直缩也不许缩成一个点
        assert_eq!(
            wheel_step_px((MIN_CROP_PX, MIN_CROP_PX), -50.0),
            (MIN_CROP_PX, MIN_CROP_PX),
            "到下限就停住"
        );
        // 贴屏右缘扩不出去：返回**实际能给到的那块**（读数与框同源，不许报一个给另一个）
        let edge = Rect::from_min_max(pos2(1520.0, 500.0), pos2(1900.0, 700.0));
        let ep = field.to_pixels(edge).expect("像素拿得到");
        let clamped = resize_keep_center(edge, ep.w + 1.0, ep.h + 1.0, field);
        let scale = field.scale().expect("这屏有比例");
        assert!(
            field.bounds.contains(clamped.max),
            "夹完不许探出屏：{:?}",
            clamped.max
        );
        assert!(
            clamped.width() <= (ep.w + 1.0) / scale + 0.001,
            "贴边那侧只能不超过请求值"
        );

        // 接线：数的是滚轮**事件**（一格 1 像素）。上一版拿平滑累计量换算百分比，
        // 那个量对"鼠标一格算多少点"没有稳定定义（触控板一次挥动能给上百），
        // 就是"太快"的来源——这里钉死不许回到那条路。
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert_eq!(
            body.matches("smooth_scroll_delta").count(),
            0,
            "不许再用平滑累计量换算步长"
        );
        assert_eq!(
            body.matches("egui::Event::MouseWheel").count(),
            1,
            "滚轮读数只许这一处进几何"
        );
        assert!(
            body.contains("resize_keep_center(rect, w_px, h_px, field)"),
            "滚轮走中心固定那一支，不另写一份算术"
        );
    }

    /// 方向钉死（W-17.5，2026-12-03 真机）：**物理向上＝放大**，与系统"自然滚动"开关无关。
    /// AppKit 的 `delta.y` 已按系统偏好换算过一次——关着时向上滚为正、开着为负——
    /// `wheel_notches` 按 `natural` 把符号统一回物理方向，两种设置都要"向上＝放大"。
    #[test]
    fn wheel_up_grows_under_both_scroll_settings() {
        assert_eq!(
            wheel_notches(3.0, false),
            1.0,
            "关着自然滚动时向上滚为正，物理向上＝放大"
        );
        assert_eq!(
            wheel_notches(-3.0, false),
            -1.0,
            "关着自然滚动时向下滚为负，物理向下＝缩小"
        );
        assert_eq!(
            wheel_notches(-3.0, true),
            1.0,
            "开着自然滚动时向上滚为负（AppKit 已换算过一次），仍要物理向上＝放大"
        );
        assert_eq!(
            wheel_notches(3.0, true),
            -1.0,
            "开着自然滚动时向下滚为正，仍要物理向下＝缩小"
        );
        assert_eq!(wheel_notches(0.0, true), 0.0, "零保留零，不许凭空滚出一格");
    }

    /// 形状核查：`MouseWheel` 那一臂必须走 `wheel_notches` 并按系统偏好换算，
    /// 且不许再出现写死的取负（防止有人把符号猜死回去——那正是 W-17.5 的病因）。
    #[test]
    fn the_wheel_arm_derives_its_sign_from_the_system_preference() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("let natural = crate::system::mouse::natural_scrolling();"),
            "换算的依据必须是系统偏好那一读，不许再手写符号"
        );
        assert!(
            body.contains("let d = wheel_notches(delta.y, natural);"),
            "滚轮格数必须走 wheel_notches(delta.y, natural) 统一换算"
        );
        assert!(
            !body.contains("-delta.y"),
            "不许把符号写死回去：关着自然滚动向上为正／开着为负，两种都要物理向上＝放大"
        );
    }

    /// 输入宽高＝**以选框中心为固定点**扩缩到那个像素尺寸（REQ-005，用户原话
    /// "修改后自动以当前选框中心点扩展到对应大小"）。2× 屏上输 1200×400 像素
    /// ⇒ 点空间必须是 600×200，中心一格不差；再读回来的格子显示的就是真实值（夹取后回显同源）。
    #[test]
    fn typing_a_pixel_size_resizes_around_the_center() {
        let field = main_screen(); // 1920×1080 点 / 3840×2160 像素 ⇒ 2 倍
        let rect = Rect::from_min_max(pos2(400.0, 300.0), pos2(800.0, 500.0));
        assert_eq!(
            Selection::from_rect(&field, rect).size_px(&field),
            Some((800.0, 400.0)),
            "读数先要报像素，不是点：这块框是 400×200 点，2× 屏上就是 800×400 像素"
        );
        let sized = resize_keep_center(rect, 1200.0, 400.0, field);
        assert_eq!(
            (sized.width(), sized.height()),
            (600.0, 200.0),
            "1200×400 像素在 2× 屏上＝600×200 点"
        );
        let drift = (sized.center() - rect.center()).length();
        assert!(drift < 0.001, "中心必须一动不动，差了 {drift}");
        assert_eq!(
            Selection::from_rect(&field, sized).size_px(&field),
            Some((1200.0, 400.0)),
            "改完之后读数与那块框同源"
        );
        // 宽度**不再写死**：一格 = 文字区 ＋ 光标位 ＋ 内边距 ＋ 描边；整条 = 两端留白 ＋ 两格
        // ＋ 分隔 ＋ 锁 ＋ 三条缝。位数变多文字区就变宽 ⇒ 格与条一起长，千位万位才装得下。
        let (three, four, five) = (digits_w("800"), digits_w("1200"), digits_w("12345"));
        assert!(three < four && four < five, "文字区必须随位数变宽");
        assert!(
            cell_w(five) > cell_w(three),
            "五位那一格必须比三位那格宽，否则四位就被切（用户拍到的就是这个）"
        );
        assert_eq!(
            strip_w(cell_w(four), cell_w(four)),
            2.0 * bar::SIDE_PAD
                + 2.0 * cell_w(four)
                + SIZE_SEP_W
                + LOCK_SLOT_W
                + 3.0 * bar::BTN_GAP,
            "整条的算式要与画它那一格的颗数、缝数一一对上"
        );
        // **正反算必须同源**：`cell_w` 加进去的那一截框，正是 egui 从外宽里扣掉的那一截
        // （`desired_width` 收的是外宽，文字区＝外宽 − `Frame::total_margin().sum().x`）。
        // 这里少扣或多扣一个数，最后一位就被切——用户 2026-11-23 那张"还是显示不全"的图，
        // 差的正好是 14 点里的 6 点（内边距被减了两遍）。
        for text in [three, four, five] {
            assert!(
                cell_w(text) - CELL_FRAME_X >= text + CELL_CURSOR - 0.001,
                "文字区装不下量出来的宽＋光标位：量的是 {text}，egui 只剩 {:?}",
                cell_w(text) - CELL_FRAME_X
            );
        }
        // 取较宽者：没在打时按真实值算，正在打长数字时按打的算
        assert_eq!(width_key("80", 1200.0), "1200", "没编辑时按真实值算宽度");
        assert_eq!(width_key("12345", 800.0), "12345", "正在打长数字时按打的算");
        // 量不出像素（屏比例不可信）就**没有这条**，而不是给一条 0 宽的浮条占着命中区
        let unscaled = Field::new(field.bounds, Vec2::ZERO);
        let (bar, second, readout) = bars_of(
            &Selection::from_rect(&unscaled, rect),
            &unscaled,
            tool_props(Tool::Rect),
            None,
        )
        .expect("有框就有药丸的位置");
        assert!(bar.width() > 0.0 && second.is_some());
        assert!(
            readout.is_none(),
            "比例不可信就不报读数，也不许留一块看不见的命中区"
        );
    }

    /// **真控件探针**：`desired_width` 收的到底是外宽还是内宽——这条不靠我读 egui 源码猜。
    /// 跑一帧 `size_cell`，把它真画出来的那格底框量下来。切字这事连着三轮（165→179→181）
    /// 都是"算式给的宽"与"控件实际拿到的宽"没对上，而观感只有像素能判，所以这里取像素。
    #[test]
    fn the_cell_frame_never_clips_the_text_it_was_measured_for() {
        // 文字区给 30 点只是替身（真量宽要 Ui），这一条要验的是**控件实际吃了多宽**
        let text = 30.0;
        let cell = cell_w(text);
        let spec = CellSpec {
            salt: "ice-probe-cell",
            actual_px: 1234.0,
            max_px: 9999.0,
            cell_pt: cell,
        };
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(600.0, 200.0))),
            ..Default::default()
        };
        raw.time = Some(0.0);
        let mut buffer = String::from("1234");
        let mut focused = false;
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = size_cell(ui, &mut buffer, spec, 0, &mut focused);
        });
        // 纹理增量要显式丢掉，不然 epaint 在 drop 时判定"有未应用的增量"直接 panic
        let shapes = std::mem::take(&mut out.shapes);
        out.drop_without_applying_deltas();
        let frame = shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Rect(r) if r.fill == CELL_BG => Some(r.rect),
                _ => None,
            })
            .expect("那一格的底框要画得出来");
        assert!(
            frame.width() <= cell + 0.5,
            "格子不许比算式给的外宽更宽：实际 {cell} 对给定 {cell}",
        );
        assert!(
            frame.width() + 0.5 >= text + CELL_FRAME_X,
            "底框必须装得下量出来的文字再加那一截框，否则最后一位就被切：\
             底框宽 {:?}，文字 {text}＋框 {CELL_FRAME_X}＝{}",
            frame.width(),
            text + CELL_FRAME_X
        );
    }

    /// 形状核查（缺陷 D-55 防回退）：编辑框的行高必须由我们自己排版锁进
    /// `TextFormat::line_height`（字号×LINE_HEIGHT_RATIO，与标注层落墨同一条），
    /// 落点必须经 `editor_origin` 拿排好的 galley 反推——不许再回到"Area 直接放在
    /// 对象原点上"的旧写法（2026-12-03 真机"双击旧件，整片文字往右下突出"）。
    #[test]
    fn the_editor_never_drops_the_area_on_the_object_origin_again() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let tight: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            tight.contains("line_height=Some("),
            "编辑框行高要锁在 TextFormat::line_height 上，缺了就是编辑器一套行距、落墨一套行距"
        );
        assert!(
            !tight.contains("letpt=input_pos("),
            "落点不许再由 input_pos 直接放在对象原点上（那会把首行墨迹右推 8、下推 4.8）"
        );
    }

    /// **真控件两帧探针**（缺陷 D-55）：再编辑时编辑框必须把**第一行的墨迹左上**压回对象原位，
    /// 且行距与落墨同一条（`字号 × LINE_HEIGHT_RATIO`）。旧写法把 Area 直接放 at：首行右偏 8、
    /// 下偏 4.8（外框内边距），行距 egui 默认 20pt 只有 21，多行越往下越不齐。三档字号同一公式、
    /// 不写死常数。文字形状第二帧才出（第一帧 shapes 里只有占位），所以跑两帧取第二帧的 shapes；
    /// 墨迹左上 = `TextShape.pos + row.pos + (glyph.pos.x, glyph.pos.y − font_ascent)`。
    #[test]
    fn the_editor_puts_the_first_line_where_the_object_inks_it() {
        let Some(fonts) = crate::fonts::definitions() else {
            // 不是 macOS／这台机器没有黑体文件：没得装就不该硬失败（同 fonts.rs 的口径）
            return;
        };
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        // 2 倍像素（真机口径，仓里的 Field 也故意用 2.0）：egui 对行高与字位按像素取整，
        // 1 倍下 14pt 的 17.5 会被取整成 18，0.01 的容差量到的就是取整噪声而不是几何。
        ctx.set_pixels_per_point(2.0);
        let frame_input = |time: f64| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
            time: Some(time),
            ..Default::default()
        };
        // 字体清单要到第一帧才建起来（egui 的 "No fonts available until first call"）
        ctx.run_ui(frame_input(0.0), |_ui| {})
            .drop_without_applying_deltas();

        for size in TEXT_SIZE {
            let font = egui::FontId::proportional(size);
            let ink = egui::Color32::BLACK;
            let line_h = size * LINE_HEIGHT_RATIO;
            let expect_h = text_layout("一\n二\n三", size).2;
            assert!((line_h * 3.0 - expect_h).abs() <= 0.01, "行距口径同源");

            // 再编辑：对象原位 (100,100) 上已经有三行字，整支交给真函数画（2026-12-04 起：
            // 以前这里自己照抄一份控件，y 被夹取覆盖那半个缺陷就是从这份抄件底下漏掉的）。
            let at = pos2(100.0, 100.0);
            let bounds = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0));
            let mut buffer = String::from("一\n二\n三");
            let id = Id::NULL.with("ice-selection.text-input").with("d55-probe");
            let draw = |ui: &egui::Ui, text: &mut String, font: &egui::FontId| {
                draw_text_editor(ui, id, at, text, font.clone(), ink, bounds);
            };

            // 第一帧：Text 形状还没出（只有占位），只跑不取
            let mut out = ctx.run_ui(frame_input(0.0), |ui| draw(ui, &mut buffer, &font));
            std::mem::take(&mut out.shapes);
            out.drop_without_applying_deltas();
            // 第二帧：取正文那个 Text 形状量墨迹
            let mut out = ctx.run_ui(frame_input(0.016), |ui| draw(ui, &mut buffer, &font));
            let shapes = std::mem::take(&mut out.shapes);
            out.drop_without_applying_deltas();
            let shape = shapes
                .iter()
                .find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.job.text == "一\n二\n三" => Some(t),
                    _ => None,
                })
                .expect("第二帧要出正文那个 Text 形状");

            // 三行各自的墨迹左上
            let mut inks = Vec::new();
            for placed in &shape.galley.rows {
                let g = placed.row.glyphs.first().expect("三行文字每行都得有字形");
                inks.push(
                    shape.pos + placed.pos.to_vec2() + egui::vec2(g.pos.x, g.pos.y - g.font_ascent),
                );
            }
            assert_eq!(inks.len(), 3, "三行文字要折成三行墨迹");
            // ① 第一行墨迹左上 == 对象原位 (100,100)。容差给**半个物理像素**（0.5/pp）：
            // egui 的 round_area_position（containers/area.rs:647）把 Area 落点取整到物理像素格
            // （pp=2 即 0.5pt 一格），ascent 的小数部分（14pt 是 1/32）落不进格子，残差最多
            // ±0.25pt＝半个物理像素；这一格不归我们管，旧缺陷的 8/4.8 是它的十几倍。
            // 行距与 galley 高不受 Area 取整影响（取整把三行一起挪），仍按 0.01。
            let tol = 0.5 / ctx.pixels_per_point();
            assert!(
                (inks[0].x - 100.0).abs() <= tol && (inks[0].y - 100.0).abs() <= tol,
                "首行墨迹要压在 (100,100)，实际 {:.4?}（字号 {size}）",
                inks.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>()
            );
            // ② 行距 == 落墨那条（text_layout 的高 / 行数＝字号×LINE_HEIGHT_RATIO）
            for pair in [inks[1].y - inks[0].y, inks[2].y - inks[1].y] {
                assert!(
                    (pair - expect_h / 3.0).abs() <= 0.01,
                    "行距 {pair} 要等于落墨的 {}（字号 {size}）",
                    expect_h / 3.0
                );
            }
            // ③ 同一 galley 的高 == 3 × 行高（TextEdit 拿它定高）
            assert!(
                (shape.galley.size().y - expect_h).abs() <= 0.01,
                "galley 高 {} 要等于 3×行高 {expect_h}（字号 {size}）",
                shape.galley.size().y
            );
        }
    }

    /// **真函数、逐帧敲**（用户 2026-12-04 真机："输入时文字一直向下；双击再聚焦又变成一个字
    /// 就自动换行"）：一个字一个字往编辑框里敲，每一帧都不许把字折成多行，框只许跟着字变宽。
    /// 必须逐帧敲——病因是框的可用宽继承自己**上一帧**的宽，预先灌好一整串再画一帧是量不出来的。
    /// 三档字号都走一遍：28pt 的一个汉字比光标留白还宽，敲键那一帧最容易当场折一行。
    #[test]
    fn the_editor_grows_with_the_typed_text_instead_of_wrapping() {
        let Some(fonts) = crate::fonts::definitions() else {
            return;
        };
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        ctx.set_pixels_per_point(2.0);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1200.0));
        let frame_input = |time: f64, events: Vec<egui::Event>| egui::RawInput {
            screen_rect: Some(screen),
            time: Some(time),
            events,
            ..Default::default()
        };
        ctx.run_ui(frame_input(0.0, vec![]), |_ui| {})
            .drop_without_applying_deltas();

        let typed = "你好世界，abc";
        for size in TEXT_SIZE {
            let font = egui::FontId::proportional(size);
            let at = pos2(600.0, 400.0);
            let mut text = String::new();
            let id = Id::NULL
                .with("ice-selection.text-input")
                .with("grow-probe")
                .with(size as usize);
            let mut measured = 0;
            let mut prev_w = 0.0f32;
            // 第一帧只画空框并要焦点，之后每帧敲一个字
            for (i, ch) in std::iter::once('\0').chain(typed.chars()).enumerate() {
                let events = if i == 0 {
                    vec![]
                } else {
                    vec![egui::Event::Text(ch.to_string())]
                };
                let mut out = ctx.run_ui(frame_input(0.016 * i as f64, events), |ui| {
                    draw_text_editor(
                        ui,
                        id,
                        at,
                        &mut text,
                        font.clone(),
                        egui::Color32::BLACK,
                        screen,
                    );
                });
                let shapes = std::mem::take(&mut out.shapes);
                out.drop_without_applying_deltas();
                assert_eq!(
                    text,
                    typed.chars().take(i).collect::<String>(),
                    "字号 {size}：第 {i} 帧敲进去的字必须进缓冲区（焦点没拿到就一个字也进不来）"
                );
                if text.is_empty() {
                    continue;
                }
                let Some(shape) = shapes.iter().find_map(|cs| match &cs.shape {
                    egui::Shape::Text(t) if t.galley.job.text == text => Some(t),
                    _ => None,
                }) else {
                    continue;
                };
                let rows: Vec<String> = shape
                    .galley
                    .rows
                    .iter()
                    .map(|r| r.row.glyphs.iter().map(|g| g.chr).collect())
                    .collect();
                assert_eq!(
                    shape.galley.rows.len(),
                    1,
                    "字号 {size}：敲到 {text:?} 时不许折行，实际排成了 {rows:?}"
                );
                assert!(
                    shape.galley.size().x + 0.5 >= prev_w,
                    "字号 {size}：框只许跟着字变宽，敲到 {text:?} 时反而从 {prev_w} 缩到 {}",
                    shape.galley.size().x
                );
                prev_w = shape.galley.size().x;
                measured += 1;
            }
            assert!(
                measured >= typed.chars().count(),
                "字号 {size}：每敲一个字都要量到一帧，实际量到 {measured} 帧"
            );
            assert_eq!(
                text, typed,
                "字号 {size}：整串都要敲进去（输入法交上来的字走的就是这条 Event::Text）"
            );
        }
    }

    /// 读数条**贴在选区左上角**（用户 2026-11-19 两次说的那句"大小还不在左上角"——
    /// 上一版按设计稿做成药丸末段，是规格记错了他的话）。三档判据各钉一条：
    /// 外侧上方够 → 贴外侧；顶到屏上缘 → 收进框内；贴右缘 → 整条往左夹。都不许压住选区或探出屏。
    /// 测试用的文字区宽替身：等宽数字下"位数 × 一位宽"。
    /// 运行时用的是 `text_w`（要 Ui 现量），这里只验算式对位数的单调与相加关系。
    fn digits_w(text: &str) -> f32 {
        text.chars().count() as f32 * 8.0
    }

    #[test]
    fn the_size_readout_sits_at_the_crops_top_left_corner() {
        let field = main_screen();
        let size = Vec2::new(strip_w(60.0, 60.0), BAR_H);
        let crop = Rect::from_min_max(pos2(400.0, 300.0), pos2(900.0, 600.0));
        let ro = bar::readout_rect(crop, size, field.bounds);
        assert_eq!(ro.min.x, crop.min.x, "左缘对齐选区左缘");
        assert_eq!(ro.max.y, crop.min.y - GAP, "贴在左上角的外侧上方，隔一条缝");
        assert!(!ro.intersects(crop), "外侧放得下就不许压住选区");
        assert!(field.bounds.contains_rect(ro), "整条在屏内：{ro:?}");

        // 顶到屏幕上缘（整屏那种截法）：外侧不够，收进框内，仍然不探出屏
        let top = Rect::from_min_max(pos2(0.0, 0.0), pos2(900.0, 300.0));
        let inside = bar::readout_rect(top, size, field.bounds);
        assert_eq!(inside.min.y, top.min.y + GAP, "外侧不够就贴框内上方");
        assert_eq!(inside.min.x, top.min.x, "框内也一样左缘对齐");
        assert!(field.bounds.contains_rect(inside));

        // 贴着屏右缘的窄框：整条往左夹，宁可左缘少贴几像素（也不许越过屏左缘）
        let right = Rect::from_min_max(pos2(1860.0, 400.0), pos2(1900.0, 500.0));
        let clamped = bar::readout_rect(right, size, field.bounds);
        assert!(
            clamped.max.x <= field.bounds.max.x + 0.001,
            "夹回屏内：{:?}",
            clamped
        );
        assert!(clamped.min.x >= field.bounds.min.x, "也不许越过屏左缘");
    }

    /// 形状核查：**读数条与药丸分家**，三样矩形出自同一支 `bars_of`；
    /// 按下落在它上面同样不许起笔、不许改框（与药丸那一条同一判据，不再各写一遍）。
    #[test]
    fn the_size_readout_is_not_in_the_pill_and_blocks_canvas_gestures() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("ice-selection.size-readout"),
            "读数条要有自己的一颗 Area，不再挤在药丸末段"
        );
        // 三样矩形出自同一支函数，而且两处喂的是**同一份 `props`**。
        // 这一条先把空白抹掉再比：`cargo fmt` 会把一处拆成多行、另一处留成一行，
        // 跟着排版写的判据下一次格式化就假失败。
        let tight: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        assert_eq!(
            tight.matches("bars_of(").count(),
            3,
            "定义一处＋调用两处（按下判定与绘制），不许再有三处各算一遍"
        );
        assert_eq!(
            tight.matches("bars_of(&next,&field,props").count(),
            2,
            "两处都必须吃这一帧判出来的那份 `props`"
        );
        assert!(
            !tight.contains("bars_of(&next,&field,tstool"),
            "几何函数不再自己认工具：属性内容由 `pill_target`/`pill_content` 一处给"
        );
        assert_eq!(
            tight
                .matches("letpill=pill_target(ts.tool,ts.selected);letprops=pill_content(")
                .count(),
            1,
            "第二颗的内容一帧只判一次：两处各判会出现\"刚长出来的那一帧被当成画布起笔\""
        );
        // 宽度只许一处算：命中判定与绘制都从 `readout_sizes` 拿，格子也从同一组数出
        assert_eq!(
            body.matches("readout_sizes(ui, &ts.size_w_text, &ts.size_h_text")
                .count(),
            2,
            "读数条宽度只许两处取（按下判定＋绘制），且必须是同一支现量函数"
        );
        // `desired_width` 收的必须是**外宽**（egui 自己会再扣一次 `Frame::total_margin`）。
        // 上一版在这里又减了一遍框，文字区净少 `CELL_FRAME_X`＝14 点 ⇒ 最后一位被切一半
        // （用户 2026-11-23 那句"还是显示不全"）。
        assert!(
            tight.contains(".desired_width(cell_pt)"),
            "格子宽原样按外宽交给 egui：再减一次框就是这次切字的那 14 点"
        );
        assert!(
            !body.contains("CELL_PAD_X") && !body.contains("CELL_EDGE_W"),
            "内边距与描边只剩一份出处（`CELL_INNER_X`/`CELL_STROKE`），旧名不许留在任何一处"
        );
        assert!(
            tight.contains("egui::Stroke::new(CELL_STROKE,CELL_EDGE)")
                && tight.contains("Margin::symmetric(CELL_INNER_Xasi8,3)"),
            "那颗 Frame 画的必须正是算式用的那两个数：画 6/1、算 8/2 迟早又切字"
        );
        assert_eq!(
            body.matches("readout.is_some_and(|ro| ro.contains(here))")
                .count(),
            1,
            "护栏把读数条也算进落在药丸上那一判"
        );
        assert!(
            !body.contains("bar_width(label_w"),
            "药丸宽度不再计读数那一项"
        );
    }

    /// 非法输入**一律不改框**（REQ-005）：空、纯空格、字母、0、负数、大过这块屏的像素上限，
    /// 都不许"顺手夹一个值进去"——那是把用户打错的一个数字变成一个他看不懂的框。
    /// 回填由 [`size_cell`] 在下一帧把格子同步回真实尺寸，所以这里只需判"放行不放行"。
    #[test]
    fn an_illegal_typed_size_changes_nothing() {
        let max = 3840.0; // 2× 屏的横向像素上限
        for bad in ["", "   ", "abc", "0", "-12", "1.5e9", "4000", "８００"] {
            assert_eq!(parse_size_cell(bad, max), None, "非法读数被放行了：{bad:?}");
        }
        assert_eq!(parse_size_cell("800", max), Some(800.0));
        assert_eq!(
            parse_size_cell(" 700 ", max),
            Some(700.0),
            "前后空格是打字时的常态，不该算非法"
        );
        assert_eq!(
            parse_size_cell("800.6", max),
            Some(801.0),
            "小数四舍五入到整像素"
        );
        assert_eq!(parse_size_cell("1", max), Some(1.0), "1 像素还在合法区");
    }

    /// **形状核查（REQ-005 的两条护栏）**：在格子里打字/回车，不许被遮罩当成画布手势，
    /// 也不许被当成"确认并钉住"。键盘门与那两格的身份都必须只有一个出处——
    /// 加一个输入格就漏一处门（这一笔就差点漏掉 command+c，以及 esc 只清了标志没交回焦点）。
    #[test]
    fn typing_in_the_size_boxes_does_not_confirm_or_paint() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("if ts.text_input.is_some() || ts.size_focused {"),
            "回车那一格要先看宽高格的焦点门，否则一次回车既改框又钉住"
        );
        assert!(
            body.contains("&& !ts.size_focused"),
            "command+c 也要过这道门：格子里打字不该把整张图复制出去"
        );
        assert_eq!(
            body.matches("fn size_cell_id").count(),
            1,
            "两格的身份只许一个出处：绘制与 esc 交回焦点必须拿到同一个 id"
        );
        assert!(
            body.contains("m.surrender_focus(size_cell_id(\"ice-selection.size-w\", display));"),
            "esc 要真把焦点交回去，只清自己那面标志不算数"
        );
        // 顺序：两份写回都得排在药丸之后，否则格子里提交的框赶不上这一帧的存盘
        let pill = body
            .find("ice-selection.style-bar")
            .expect("第二颗样式药丸要有出处");
        let write_back = body
            .find("insert_temp(sel_key(display), (frozen_id, next))")
            .expect("选框那一份写回要有出处");
        let tool_write = body
            .find("insert_temp(tool_key(display), (frozen_id, ts.clone()))")
            .expect("工具那一份写回要有出处");
        assert!(
            pill < write_back,
            "药丸必须画在写回之前，提交结果才赶得上这一帧的存盘"
        );
        assert!(write_back < tool_write, "两份写回挨在一起排在最后");
        assert!(
            body.matches("ts.size_focused = false;").count() >= 2,
            "焦点门每帧清一次（画药丸前）＋ esc 那一层各一次"
        );
    }

    /// 比例锁（REQ-006）：**拖角必须守住锁定的比例**，锚角一动不动；再按一下解除后恢复自由。
    /// 这里钉的是"以用户拖得更狠的那根轴为准"这条规则——两根都听用户的等于没锁，
    /// 永远只听宽会在拖竖边时像卡住。
    #[test]
    fn a_locked_corner_drag_keeps_the_ratio_and_the_anchor() {
        let rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 325.0)); // 16:10
        let lock = Some(16.0 / 10.0);
        // 往右下角方向拖一大截（横向拖得比纵向狠）：高必须被反推，宽听用户的
        let out = resize(rect, 4, pos2(900.0, 800.0), lock);
        assert_eq!(out.min, rect.min, "对角（左上）钉死不动");
        assert!(
            (out.width() / out.height() - 16.0 / 10.0).abs() < 0.001,
            "比例歪了：{:?}",
            out.size()
        );
        assert!(
            out.width() > rect.width() && out.height() > rect.height(),
            "整体在放大"
        );
        // 竖着拖得狠：反过来由高定尺寸
        let tall = resize(rect, 4, pos2(520.0, 900.0), lock);
        assert!(
            (tall.width() / tall.height() - 16.0 / 10.0).abs() < 0.001,
            "比例该由拖得更狠的那根轴定：{:?}",
            tall.size()
        );
        assert_eq!(tall.min, rect.min);
        // 不锁：恢复自由（同一处拖动出来的就是鼠标那个点）
        let free = resize(rect, 4, pos2(900.0, 800.0), None);
        assert_eq!((free.max.x, free.max.y), (900.0, 800.0), "没锁就该跟手");
    }

    /// 边把手（只动一根轴的那种）在锁定下沿**不动的那根轴绕中心**长——
    /// 绕中心是为了框不往一边跳；钉对角那条规则在这儿用不上（没有角当锚）。
    #[test]
    fn a_locked_edge_drag_grows_symmetrically_across_the_other_axis() {
        let rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(500.0, 300.0)); // 2:1
        let lock = Some(2.0);
        // 拖右把手往外：宽跟手，高绕原中心长
        let out = resize(rect, 3, pos2(700.0, 300.0), lock);
        assert_eq!(out.width(), 600.0, "宽该跟到鼠标（700 − 100）");
        assert_eq!(out.height(), 300.0, "高按 2:1 反推");
        assert_eq!(
            out.center().y,
            rect.center().y,
            "另一根轴绕中心，框不许往下跳"
        );
        assert_eq!(out.min.x, rect.min.x, "左边这侧仍钉住");
    }

    /// 夹过屏之后比例**必须还是那个比例**（REQ-006 的"越界夹取后比例保持"）。
    /// 只许往小里收：放大就又探出屏了，那是比"比例歪一点"更坏的坑。
    #[test]
    fn clamping_at_the_screen_edge_shrinks_back_to_the_ratio() {
        let field = main_screen();
        let lock = Some(16.0 / 9.0);
        let mut sel = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(960.0, 540.0)),
        );
        // 抓右下角把手，一路拖到屏外（拖出来的那块会被夹到屏角，比例就歪了）
        sel.press(&field, handle_center(sel.rect.unwrap(), 4), HANDLE_RADIUS);
        sel.drag(&field, pos2(9_999.0, 9_999.0), lock);
        let out = sel.rect.expect("拖出来了");
        assert!(
            field.bounds.contains(out.max),
            "不许探出屏：{:?} 对 {:?}",
            out.max,
            field.bounds.max
        );
        assert!(
            (out.width() / out.height() - 16.0 / 9.0).abs() < 0.01,
            "夹过屏之后比例该收回来，实际 {:?}",
            out.size()
        );
        sel.release(&field, pos2(9_999.0, 9_999.0), lock);
        let ended = sel.rect.expect("松手仍是那块");
        assert!(
            (ended.width() / ended.height() - 16.0 / 9.0).abs() < 0.01,
            "松手那一下不许把比例弄歪：松手后 {:?}",
            ended.size()
        );
    }

    /// 输入格与滚轮在锁定下**由一根轴反推另一根**（同一支 `locked_pair`，两处不许各写一份）。
    /// 没锁就是"这根听你的、那根保持原样"。
    #[test]
    fn typing_or_scrolling_one_axis_derives_the_other_under_lock() {
        let r = 16.0 / 9.0;
        // 锁着：改宽 1600 → 高 900
        assert_eq!(locked_pair(true, 1600.0, 500.0, Some(r)), (1600.0, 900.0));
        // 锁着：改高 900 → 宽 1600
        let (w, h) = locked_pair(false, 900.0, 1234.0, Some(r));
        assert!(
            (w - 1600.0).abs() < 0.001 && (h - 900.0).abs() < 0.001,
            "{w} × {h}"
        );
        // 没锁：另一根原样带过（这就是 REQ-005 的"只改一根"）
        assert_eq!(locked_pair(true, 1600.0, 500.0, None), (1600.0, 500.0));
        assert_eq!(locked_pair(false, 900.0, 1234.0, None), (1234.0, 900.0));
        // 极窄比例反推也不许给出 0 或负（后面除一下就成 NaN，一路带到夹取里就是"框不见了"）
        let (w2, h2) = locked_pair(true, 1.0, 900.0, Some(200.0));
        assert!(w2 >= 1.0 && h2 >= 1.0, "{w2} × {h2}");
    }

    /// 锁按钮那一下**只切锁、不改当前框的尺寸**（REQ-006 原话），且新一轮截图回到未锁定。
    #[test]
    fn the_lock_button_toggles_without_touching_the_box() {
        // 没锁 → 锁住此刻的实际比例（1600×900 就是 16:9）
        let locked = toggle_aspect(None, (1600.0, 900.0));
        assert!(locked.is_some(), "按下该锁上");
        assert!(
            (locked.unwrap() - 16.0 / 9.0).abs() < 1e-6,
            "锁的必须是此刻的比例"
        );
        // 已锁 → 解除
        assert_eq!(toggle_aspect(locked, (1600.0, 900.0)), None);
        // 退化（高度 0，还没框出东西）不许锁出个 inf/NaN
        assert_eq!(toggle_aspect(None, (500.0, 0.0)), None);
        // 默认未锁；`ToolState` 每轮新建 ⇒ 新一轮截图自动复位
        assert_eq!(ToolState::default().aspect_lock, None);
    }

    /// **复制事件的门**（CHG-024 v0.2 REQ-502）：手里有框、宽高格没拿焦点、
    /// 文字输入框没开着——三关少一关都不复制，输入开着就归输入框。
    #[test]
    fn the_copy_event_gate_requires_a_rect_and_a_free_keyboard() {
        let mut ts = ToolState::default();
        assert!(
            copy_ready(&ts, true),
            "默认态（无输入、无宽高焦点）手里有框就该复制"
        );
        assert!(
            !copy_ready(&ts, false),
            "手里没框不许替用户猜一块全屏当这张图"
        );
        ts.text_input = Some((pos2(10.0, 10.0), "正在打".to_string()));
        assert!(!copy_ready(&ts, true), "文字框开着要让给输入框，不被抢");
        ts.text_input = None;
        ts.size_focused = true;
        assert!(!copy_ready(&ts, true), "宽高格拿着焦点同样让");
    }

    /// 形状核查：锁按钮那颗不许拿字符当图标（D-5 那族）、激活底不许实心白（D-48 那族），
    /// 而且拖框那两条出口（drag / release）**都必须**带上比例锁——
    /// 漏了 release 就会"拖的时候好好的、松手那一下歪掉"。
    #[test]
    fn the_lock_is_wired_into_both_the_drag_and_the_release() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("next.drag(&field, here, ts.aspect_lock);")
                && body.contains("next.drag(&field, to, ts.aspect_lock);"),
            "两条拖框出口都要带上锁"
        );
        assert_eq!(
            body.matches("next.release(&field, here, ts.aspect_lock);")
                .count(),
            2,
            "两条松手出口都要带上锁（release 内部还有一次 drag）"
        );
        assert!(
            body.contains("egui::Color32::from_white_alpha(if locked { 40 } else { 18 })"),
            "锁上的那一格用淡白底，不许实心白（D-48）"
        );
        assert!(
            body.contains("lock_button(ui, ts.aspect_lock.is_some())")
                && !body.contains("ui.button(\"锁\""),
            "锁按钮是线稿那颗，不是中文按钮"
        );
        // 滚轮在锁定下也不许把比例滚歪
        assert!(
            body.contains("match ts.aspect_lock {\n                        Some(r) => (w_px / r).max(MIN_CROP_PX),"),
            "滚轮要以一根轴反推另一根，不许两轴各加一格让比例慢慢漂"
        );
    }

    /// 回归同步（REQ-007）：**本包不许渗进贴图那条药丸**。`pill.rs` 里既不能出现遮罩新增的
    /// 任何一件几何（第三档放置、第二颗定位、读数条、比例锁），也不能出现遮罩的样式控件；
    /// 它仍只读共用件的 `bar::side`——缝与翻转判据全场一份，这是 CHG-011 立的规矩。
    #[test]
    fn this_package_does_not_touch_the_texture_pill() {
        let pill = crate::system::implementation_lines(include_str!("pill.rs"));
        for banned in [
            "readout_rect",
            "style_bar_rect",
            "inside_rect",
            "fits_outside",
            "style_width",
            "style_dropdowns",
            "aspect_lock",
            "crop_moving",
        ] {
            assert!(
                !pill.contains(banned),
                "贴图药丸引用了本包只为遮罩加的东西：{banned}"
            );
        }
        assert!(
            pill.contains("bar::side("),
            "贴图那条应仍读共用件的翻转判据，不是自己另写一套"
        );
    }

    /// 回归同步：样式、宽高输入文本、比例锁**全是运行态**，一个字节都不许进配置文件。
    /// 钉的是实现段（注释已被剥掉），所以"不进 config"写在注释里不算数。
    #[test]
    fn the_mask_writes_no_config_keys() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        for banned in ["config", "Config", "toml", "save_"] {
            assert!(
                !body.contains(banned),
                "遮罩实现段出现了配置读写的影子：{banned}"
            );
        }
    }

    /// **时长这一维必须参与判定**（用户 2026-11-23 第二次报："框选还是太灵敏了"）。
    /// 只按尺寸判就是在猜手抖多少，而"移动到目标上顺手一按"那 50~150 毫秒里指针一直在动，
    /// 块能拖到几十点——12 点、24 点都拦不住。按住不超过四分之一秒就按单击处理，
    /// 但块大到不像话（>120 点）时不算，那是真想裁一块。
    #[test]
    fn a_fast_flick_is_a_click_even_when_the_box_is_bigger() {
        let field = main_screen();
        let at = pos2(700.0, 400.0);
        // 甩出 60 点（远超 24 点的无条件档），但只按住 0.10 秒 ⇒ 单击
        let mut fast = Selection::fresh();
        fast.press(&field, at, HANDLE_RADIUS);
        fast.drag(&field, pos2(760.0, 440.0), None);
        fast.release(&field, pos2(760.0, 440.0), None);
        assert!(
            fast.rect.is_some_and(|r| r.width() > CLICK_TAP_MAX_PT),
            "先确认这块确实超过了尺寸那一档，否则这条测试没测到时长"
        );
        assert!(
            fast.settle_tap(0.10),
            "按住 0.1 秒、60 点 ⇒ 快速甩动，算单击"
        );
        assert!(fast.rect.is_none(), "甩出来的小块要丢掉，才去认窗");

        // 同一块，但按住 1.2 秒 ⇒ 是真想裁一块，不算单击
        let mut slow = Selection::fresh();
        slow.press(&field, at, HANDLE_RADIUS);
        slow.drag(&field, pos2(760.0, 440.0), None);
        slow.release(&field, pos2(760.0, 440.0), None);
        assert!(!slow.settle_tap(1.2), "拖住一秒多，是框选不是单击");
        assert!(slow.rect.is_some(), "框要留着");

        // 再快也不许吞掉真正的大块：甩出 300 点 ⇒ 不是单击
        let mut big = Selection::fresh();
        big.press(&field, at, HANDLE_RADIUS);
        big.drag(&field, pos2(1000.0, 700.0), None);
        big.release(&field, pos2(1000.0, 700.0), None);
        assert!(!big.settle_tap(0.05), "300 点的大块即使按得再快也不是单击");
        assert_eq!(
            big.rect.map(|r| (r.width(), r.height())),
            Some((300.0, 300.0)),
            "大块不许被吞"
        );
    }

    /// 橡皮的线稿必须是**一块斜放的长方形**，不是菱形：长边至少是短边的两倍。
    /// 这条不是审美洁癖——四个点几乎等距时画出来就是个菱形，任何尺寸都读不出"橡皮"，
    /// 用户 2026-11-23 的读法是"扁扁的"。判据直接算常量表里的边长。
    #[test]
    fn the_eraser_glyph_is_a_long_block_not_a_rhombus() {
        let c = ERASER_CORNERS;
        let side =
            |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let long = side(c[1], c[2]).max(side(c[3], c[0]));
        let short = side(c[0], c[1]).max(side(c[2], c[3]));
        assert!(
            long / short >= 2.0,
            "橡皮该是长条块：长 {:.2} 短 {:.2}（比值 {:.2}）",
            long,
            short,
            long / short
        );
        // 橡皮头那条分界不许斜穿整块（那样填色会变成半个块，读不出"头"）
        let head = side(ERASER_HEAD[0], ERASER_HEAD[1]);
        assert!(
            head <= short * 1.6,
            "橡皮头分界线太长：{head:.2} 对短边 {short:.2}"
        );
    }

    /// 代码形状：**任何工具按下都先问八个把手**，拖把手那一格不许同时预览一支新笔迹；
    /// 选框拖动仍然只有 `crop_moving` 那一扇门（两个入口、一扇门，不另写第二套）。
    #[test]
    fn crop_handles_win_over_a_new_stroke_in_tool_state() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains(
                "let on_handle = next.rect.is_some_and(|rect| on_crop_handle(rect, here));"
            ),
            "把手那一问要在起笔之前"
        );
        assert!(
            body.contains("} else if on_handle {"),
            "落在把手上就不起笔，这一整段交回选框状态机"
        );
        assert!(
            body.contains("if ts.dragging && !ts.crop_moving && ts.moving.is_none()"),
            "拖把手那一格不许同时画一支预览箭头"
        );
        assert_eq!(
            body.matches("ts.crop_moving = true").count(),
            2,
            "同一扇门两个入口：鼠标工具那段＋把手这格，不许开第二套选框拖动"
        );
        // 把手判据不许自带第二个容差数：与状态机同一个 HANDLE_RADIUS
        assert!(
            body.contains("here.distance(handle_center(rect, handle)) <= HANDLE_RADIUS"),
            "把手容差与状态机同源，否则会出现看着能抓、实际抓不到的第二种读数"
        );
    }

    /// 标注层**按选区裁**（用户 2026-11-19 抓到："我画了个箭头，然后缩小截图框，超出截图框的
    /// 箭头竟然还存在！不过固定后就没有了，只剩一截"）——那就是"看到的≠拿到的"。
    /// 几何与代码形状各钉一条：uv 只有一处算，满幅 uv 只许留给压暗那一层。
    #[test]
    fn the_annotation_layer_is_clipped_to_the_crop() {
        let points = Vec2::new(1920.0, 1080.0);
        assert_eq!(
            uv_of(
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0)),
                points,
                Vec2::ZERO
            ),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            "整屏那块就是满幅，裁切不许动它"
        );
        assert_eq!(
            uv_of(
                Rect::from_min_max(pos2(0.0, 0.0), pos2(960.0, 540.0)),
                points,
                Vec2::ZERO
            ),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(0.5, 0.5)),
            "半块给半块的比例"
        );
        let mid = uv_of(
            Rect::from_min_max(pos2(300.0, 200.0), pos2(800.0, 600.0)),
            points,
            Vec2::ZERO,
        );
        assert!(
            (mid.min.x - 300.0 / 1920.0).abs() < 1e-6 && (mid.max.y - 600.0 / 1080.0).abs() < 1e-6,
            "框在中部取的是那一片的分数，不是满幅"
        );
        // 幕布顶上向屏外探出一截（`cover::TOP_OVERHANG`）以后，屏的内容在窗口里下移那么多。
        // 这一条钉住"减掉那一截"真的做了：整屏框配内缩原点 = 仍然是满幅 uv。
        // 不减就是画面上移一截、与选框错开——看到的与拿到的对不上（同一形状的旧缺陷：偏 63 像素）。
        let at = Vec2::new(0.0, crate::system::cover::TOP_OVERHANG);
        assert_eq!(
            uv_of(
                Rect::from_min_size(at.to_pos2(), points),
                points,
                Vec2::new(0.0, crate::system::cover::TOP_OVERHANG)
            ),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            "内缩后的整屏框仍取满幅：uv 与 Field 用的是同一个探出量"
        );

        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains(".image(tex, rect, uv_of(rect, points, pad), egui::Color32::WHITE)"),
            "标注层必须画在选区那块、只取选区那段 uv"
        );
        assert_eq!(
            body.matches("Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))")
                .count(),
            1,
            "满幅 uv 只许出现在压暗那一层（背景与标注都按选区取）"
        );
        assert_eq!(body.matches("fn uv_of").count(), 1, "uv 的除法只有一处");
    }

    /// 第二颗的**宽度算式与摆放它的版式同一口径**：n 颗下拉横排＝n 颗宽 + (n − 1) 条颗间缝 + 两端留白。
    /// 算少一条缝，最后一颗就会掉到第二行——药丸只有一行高，那时真机读法就是"颜色那颗不见了"。
    /// 用户 2026-11-23 把属性全部搬进这一颗之后，**项数按工具变**（三/二/一），
    /// 所以这一条要每张表各核一遍，而不是只核三颗那一支。
    #[test]
    fn the_style_pill_width_matches_its_own_layout() {
        for (tool, items) in [(Tool::Arrow, 3usize), (Tool::Text, 2), (Tool::Eraser, 1)] {
            let props = tool_props(tool);
            assert_eq!(props.len(), items, "{tool:?} 的属性项数变了");
            let size = style_bar(props).expect("有属性就该有第二颗");
            let laid_out = 2.0 * bar::SIDE_PAD
                + props.iter().map(|p| p.slot_width()).sum::<f32>()
                + (items as f32 - 1.0) * bar::BTN_GAP;
            assert_eq!(
                size.x, laid_out,
                "{tool:?}：{items} 项的宽必须＝各项宽＋(项数−1) 条缝＋两端留白"
            );
        }
        assert!(
            style_bar(NO_PROPS).is_none(),
            "没有属性项就没有这一颗——也不许留一条只剩两端留白的空黑底"
        );
        let size = style_bar(LINE_PROPS).expect("箭头该展开第二颗");
        assert!(
            size.x > 3.0 * OPT_W + 2.0 * bar::BTN_GAP,
            "药丸宽必须容得下三颗下拉＋缝，且线样式那颗比另两颗宽（示例线才看得清）：给的是 {:?}",
            size.x
        );
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        for salt in [
            "ice-selection.line-style",
            "ice-selection.thickness",
            "ice-selection.color",
        ] {
            assert!(body.contains(salt), "三项里少了这一颗下拉：{salt}");
        }
        assert_eq!(
            body.matches("ComboBox::from_id_salt").count(),
            3,
            "下拉总共这三颗（`style_dropdowns` 里一项一支）：主药丸那一处已搬走，各写一份迟早分岔"
        );
    }

    /// 选中态改样式：**这一帧第二颗里没有线样式那项，就不许顺手把对象改回实线**。
    /// 序号/文字/马赛克/橡皮现在也展开第二颗了，可它们的表里根本没有线样式这个读者；
    /// 鼠标更特殊——给哪几项取决于选中那一件。判据统一收成"表里有没有 `Prop::LineStyle`"。
    #[test]
    fn the_mouse_tool_must_not_flatten_an_objects_line_style() {
        for tool in [Tool::Rect, Tool::Arrow, Tool::Line, Tool::Pencil] {
            assert_eq!(
                restyle_line_style(
                    tool_props(tool).contains(&Prop::LineStyle),
                    LineStyle::Dashed
                ),
                Some(LineStyle::Dashed),
                "{tool:?} 第二颗有线样式那项，改样式连着它一起改"
            );
        }
        for tool in [
            Tool::Select,
            Tool::Number,
            Tool::Text,
            Tool::Mosaic,
            Tool::Eraser,
        ] {
            assert_eq!(
                restyle_line_style(
                    tool_props(tool).contains(&Prop::LineStyle),
                    LineStyle::Solid
                ),
                None,
                "{tool:?} 的表里没有线样式：改大小/颜色可以，动线样式不行"
            );
        }
        // 选中那一件的表说了算（D-52 改判后不再分"鼠标/绘制工具"）：线类有线样式那项，
        // 序号/文字没有，没选中就压根没有第二颗。
        assert!(
            pill_content(&line_objects(), pill_target(Some(Tool::Line), Some(0)))
                .contains(&Prop::LineStyle),
            "选中一件线类，这一帧才有线样式那项"
        );
        assert!(
            !pill_content(&text_objects(), pill_target(Some(Tool::Line), Some(0)))
                .contains(&Prop::LineStyle),
            "选中文字没有线样式这回事"
        );
        assert!(
            !pill_content(&line_objects(), pill_target(Some(Tool::Select), None))
                .contains(&Prop::LineStyle),
            "手上没选中东西，鼠标那一帧根本没有第二颗"
        );
    }

    /// D-52（用户 2026-11-30）：**对象建完，属性就归对象自己**。选中态的显示必须从那一件
    /// 对象自己的落墨值折回档位——折法与 `restyle_selected` 喂数值那张表同一张。
    #[test]
    fn a_selected_object_shows_its_own_slots() {
        // 线类：宽度按 scale 折回线宽档，颜色精确对色板，线样式照它自己那条
        let line = Shape::Line {
            a: (0.0, 0.0),
            b: (10.0, 0.0),
            width: THICKNESS[2] * 2.0,
            color: PALETTE[3],
            style: LineStyle::Dashed,
        };
        let s = object_style(&line, 2.0);
        assert_eq!(
            (s.thickness_idx, s.color_idx, s.line_style),
            (2, 3, LineStyle::Dashed)
        );
        // 序号走圆号半径那张表：按线宽折会把 14 点的号认成第 0 档（上一版在这栽过）
        let serial = Shape::Serial {
            center: (0.0, 0.0),
            radius: BADGE_RADIUS[1] * 2.0,
            number: 2,
            color: PALETTE[0],
        };
        assert_eq!(object_style(&serial, 2.0).thickness_idx, 1);
        // 文字走字号那张表
        let text = Shape::Text {
            at: (0.0, 0.0),
            text: "字".into(),
            font_size: TEXT_SIZE[2] * 2.0,
            color: PALETTE[4],
        };
        assert_eq!(object_style(&text, 2.0).thickness_idx, 2);
        // 折不回来（拿不到 scale / 值不在任何档上）退回默认档：宁可显示默认，
        // 也不许显示一个不存在的档
        assert_eq!(
            object_style(&line, 0.0).thickness_idx,
            ToolStyle::default().thickness_idx
        );
        let odd = Shape::Rect {
            a: (0.0, 0.0),
            b: (1.0, 1.0),
            width: THICKNESS[0],
            color: [1, 2, 3, 4],
            style: LineStyle::Solid,
        };
        assert_eq!(object_style(&odd, 1.0).color_idx, 0);
    }

    /// 一件线类对象组成的列表（第二颗归属那张表要用）。
    fn line_objects() -> std::sync::Arc<std::sync::Mutex<ObjectList>> {
        objects_with(Shape::Line {
            a: (0.0, 0.0),
            b: (4.0, 0.0),
            width: THICKNESS[1],
            color: PALETTE[0],
            style: LineStyle::Solid,
        })
    }

    /// 一件文字对象组成的列表。
    fn text_objects() -> std::sync::Arc<std::sync::Mutex<ObjectList>> {
        objects_with(Shape::Text {
            at: (0.0, 0.0),
            text: "字".into(),
            font_size: TEXT_SIZE[1],
            color: PALETTE[0],
        })
    }

    /// 只放一件对象的列表。
    fn objects_with(shape: Shape) -> std::sync::Arc<std::sync::Mutex<ObjectList>> {
        let list = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
        list.lock().unwrap().objects.push(AnnoObject {
            shape,
            erased: Vec::new(),
        });
        list
    }

    /// REQ-002（用户 2026-11-19 点名）：**样式每工具各存一格**——改箭头的三样，
    /// 直线/框/铅笔/序号/文字都不许被带走；切回箭头仍显示箭头自己那套。
    #[test]
    fn styles_are_per_tool_not_shared() {
        let mut ts = ToolState::default();
        // 默认值＝本包之前的全局默认（中档、红、实线），第一次画什么都不该变样
        for tool in [
            Tool::Rect,
            Tool::Arrow,
            Tool::Line,
            Tool::Pencil,
            Tool::Number,
            Tool::Text,
        ] {
            let s = ts.style_of(tool);
            assert_eq!(s.thickness_idx, 1, "{tool:?} 默认中档");
            assert_eq!(s.color_idx, 0, "{tool:?} 默认红");
            assert_eq!(s.line_style, LineStyle::Solid, "{tool:?} 默认实线");
        }
        // 改箭头那一格
        ts.style_of(Tool::Arrow).color_idx = 3;
        ts.style_of(Tool::Arrow).thickness_idx = 2;
        ts.style_of(Tool::Arrow).line_style = LineStyle::Dashed;
        // 其余各格一律不动
        for tool in [
            Tool::Rect,
            Tool::Line,
            Tool::Pencil,
            Tool::Number,
            Tool::Text,
        ] {
            let s = ts.style_of(tool);
            assert_eq!(s.color_idx, 0, "{tool:?} 不许被箭头的改色带走");
            assert_eq!(s.thickness_idx, 1, "{tool:?} 不许被箭头的改粗带走");
            assert_eq!(
                s.line_style,
                LineStyle::Solid,
                "{tool:?} 不许被箭头的样式带走"
            );
        }
        // cur() 跟着激活工具走
        ts.tool = Some(Tool::Arrow);
        assert_eq!(ts.cur().line_style, LineStyle::Dashed);
        ts.tool = Some(Tool::Line);
        assert_eq!(
            ts.cur().line_style,
            LineStyle::Solid,
            "切到直线读的是直线自己那格"
        );
        // 没激活工具（选区态）读数不许 panic，给默认
        ts.tool = None;
        assert_eq!(ts.cur().color_idx, 0);
    }

    /// **形状核查（V-006）：样式读取必须只有一个来源**。裸的全局档索引一旦回来，
    /// "改箭头把直线也带走了"那类串味就复发；控件写回也必须指名槽位。
    #[test]
    fn style_reads_have_a_single_source() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            !body.contains("ts.thickness_idx") && !body.contains("ts.color_idx"),
            "不许再有裸读全局档：读写都要过 cur()/style_of()"
        );
        assert!(
            body.contains("styles: [ToolStyle; STYLE_SLOTS]"),
            "样式必须是按工具分格的数组"
        );
        assert!(
            body.contains("&mut slot.thickness_idx") && body.contains("&mut slot.color_idx"),
            "下拉写的是传进来那一份档（`&mut ToolStyle`），不许再摸 `ts` 里的「当前」"
        );
        // D-52（用户 2026-11-30 定）：这一份档归谁由 `pill_target` 一处判，
        // 归对象就只改那一件、归工具才写工具那格。两条都不许有第二条路。
        assert!(
            body.contains("ts.styles[style_slot(tool)] = working")
                && body.contains("Pill::Object(idx) =>"),
            "两条写回各一处：赋予档写格、选中态改对象"
        );
        // 鼠标没有赋予档：任何路径都不许把档写回 Select 那一格
        assert!(
            !body.contains("style_of(Tool::Select)") && !body.contains("style_slot(Tool::Select)"),
            "鼠标不下笔，它那一格永远不该被写"
        );
        // 上一版那条跨帧对比是切工具那帧静默改对象的来源（D-52）
        assert!(
            !body.contains("pre_selected") && !body.contains("pre_style"),
            "选中态与赋予档不许再拿跨帧的旧值对比来判"
        );
    }

    /// 选中改"大小"时，喂给引擎的那个数必须来自**这一件自己的那张档表**：
    /// 文字是字号、序号是圆号半径、其余是线宽。都拿 `THICKNESS`（最大 7 点）糊上去，
    /// 序号那颗下拉会把 14 点的号压成 7 点——"点了有反应、但改错了"比没反应更难查
    /// （用户 2026-11-23 让"顺手修"的就是这一条：先前序号根本不吃 width）。
    #[test]
    fn restyle_feeds_each_shape_its_own_tier_array() {
        let field = main_screen(); // 2× 屏：档值要换成物理像素
        let shapes = [
            Shape::Text {
                at: (1.0, 1.0),
                text: "hi".into(),
                font_size: TEXT_SIZE[0],
                color: PALETTE[0],
            },
            Shape::Serial {
                center: (1.0, 1.0),
                radius: BADGE_RADIUS[0],
                number: 1,
                color: PALETTE[0],
            },
            Shape::Rect {
                a: (0.0, 0.0),
                b: (9.0, 9.0),
                width: THICKNESS[0],
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
        ];
        let want = [TEXT_SIZE[2], BADGE_RADIUS[2], THICKNESS[2]];
        for (shape, one) in shapes.iter().zip(want) {
            let objects = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
            objects.lock().unwrap().push(AnnoObject {
                shape: shape.clone(),
                erased: vec![],
            });
            restyle_selected(&objects, field, 0, 2, 0, None);
            let ol = objects.lock().unwrap();
            let got = match &ol.objects[0].shape {
                Shape::Text { font_size, .. } => *font_size,
                Shape::Serial { radius, .. } => *radius,
                Shape::Rect { width, .. } => *width,
                _ => unreachable!("这一件本来就不该在这一列里"),
            };
            assert_eq!(
                got,
                one * 2.0,
                "{shape:?}：大小那一档必须按自己的表换成物理像素喂进去"
            );
        }
    }

    /// **抓取判据表**（用户 2026-11-19 裁定，逐条钉住，防止再来回摆）：
    /// 鼠标拖所有；框/箭头/直线/文字只拖自己那一类；铅笔/序号/马赛克/橡皮一律不拖。
    #[test]
    fn grab_table_matches_the_users_ruling() {
        let all = vec![
            Shape::Rect {
                a: (0.0, 0.0),
                b: (9.0, 9.0),
                width: 2.0,
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
            Shape::Arrow {
                from: (0.0, 0.0),
                to: (9.0, 9.0),
                width: 2.0,
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
            Shape::Line {
                a: (0.0, 0.0),
                b: (9.0, 0.0),
                width: 2.0,
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
            Shape::Pencil {
                points: vec![(0.0, 0.0), (9.0, 9.0)],
                width: 2.0,
                color: PALETTE[0],
                style: LineStyle::Solid,
            },
            Shape::Serial {
                center: (0.0, 0.0),
                radius: 8.0,
                number: 1,
                color: PALETTE[0],
            },
            Shape::Text {
                at: (0.0, 0.0),
                text: "字".into(),
                font_size: 20.0,
                color: PALETTE[0],
            },
            Shape::Mosaic {
                points: vec![(0.0, 0.0), (9.0, 9.0)],
                width: 8.0,
                block: 8,
            },
        ];
        // ① 鼠标：什么都拖
        for shape in &all {
            assert!(tool_grabs(Tool::Select, shape), "鼠标该拖得动 {shape:?}");
        }
        // ② 框/箭头/直线/文字：只拖自己那一类
        assert!(tool_grabs(Tool::Rect, &all[0]) && !tool_grabs(Tool::Rect, &all[1]));
        assert!(tool_grabs(Tool::Arrow, &all[1]) && !tool_grabs(Tool::Arrow, &all[0]));
        assert!(tool_grabs(Tool::Line, &all[2]) && !tool_grabs(Tool::Line, &all[1]));
        // 文字：用户 2026-11-19 晚改口"文字还是改为本身能拖动，文字工具应该能选中自己的对象"
        assert!(
            tool_grabs(Tool::Text, &all[5]) && !tool_grabs(Tool::Text, &all[4]),
            "文字工具要能选中自己的文字，但不许抢序号"
        );
        // ③ 铅笔/序号/马赛克/橡皮：什么都不拖（要挪都归鼠标）
        for tool in [Tool::Pencil, Tool::Number, Tool::Mosaic, Tool::Eraser] {
            for shape in &all {
                assert!(
                    !tool_grabs(tool, shape),
                    "{tool:?} 不许拖 {shape:?}（用户：铅笔线只有鼠标拖得动；序号与马赛克不能拖自己之前的对象）"
                );
            }
        }
    }

    /// **形状核查：esc 先退工具、不取消遮罩**（REQ-006）。工具态那一支不许推 Cancel。
    #[test]
    fn escape_exits_the_tool_before_it_cancels_the_mask() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("if ts.tool.is_some() {"),
            "esc 必须先问工具态：有工具先退工具，框还在"
        );
    }

    /// **形状核查：绘制工具与选区互斥；鼠标工具是唯一被允许接回选框的工具态**。
    /// 背景：REQ-006 的"默认不变"要求八件绘制工具的手势绝不碰 `next`（选框）；
    /// 而用户 2026-11-19 点名要"鼠标工具在框外空白按住拖——整个选框跟着挪"，
    /// 所以互斥从"工具态一律不碰"收窄成"只有 Tool::Select 那一段可以整段委托给
    /// 选框状态机（press/drag/release 同一台、不旁路几何）"。这条判据用**段切**表达：
    /// ① `Some(Tool::Select) => {` 到 `Some(Tool::Number) => {` 之间允许且必须出现
    ///    `next.press/drag/release` 各一次（委托在）；② 其余工具分支整段不许出现 `next.`。
    #[test]
    fn tool_gestures_and_selection_gestures_are_mutually_exclusive() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            body.contains("if ts.tool.is_none() {"),
            "选区手势只在没有激活工具时走"
        );
        // ① 鼠标工具那一段：整段委托给选框状态机，三拍齐
        let sel_from = body
            .find("Some(Tool::Select) => {")
            .expect("Select 分支得有出处");
        let sel_to = body
            .find("Some(Tool::Number) => {")
            .expect("Number 分支得有出处");
        let select_branch = &body[sel_from..sel_to];
        assert!(
            select_branch.contains("next.press(&field, here, HANDLE_RADIUS)")
                && select_branch.contains("ts.crop_moving = true"),
            "鼠标工具落在无对象处必须整段委托选框状态机（挪框/调大小/画新框走已验证的那台）"
        );
        // ② 其余区域（Number 分支起到写回前）：这里既有绘制工具的收口，也有**共享**的
        //    拖拽/松手块（Select 抓框的 drag/release 就住在共享块里）。所以判据不是"整段
        //    不许碰选框"，而是：`next.press` 一次都不许出现（按下分派只在 Select 段里），
        //    而 drag/release 各只能出现一次、且必须紧跟在各自的门之后——门掉了就等于
        //    绘制工具也会挪框，那才是这次改动最不该犯的事。
        let to = body
            .find("if ts != tool_before")
            .expect("工具态写回得有出处");
        let draw_tools = &body[sel_to..to];
        assert!(
            !draw_tools.contains("next.press"),
            "绘制工具区不许按下选框状态机（按下委托只归 Select 段）"
        );
        // 按行核对"门→那一拍"的相邻关系（不靠缩进空格数，改动重排不会误伤）
        let lines: Vec<&str> = draw_tools.lines().map(str::trim).collect();
        let gated_next_line = |gate: &str, call: &str| -> bool {
            lines
                .iter()
                .position(|l| *l == gate)
                .and_then(|i| lines.get(i + 1))
                .is_some_and(|n| n.starts_with(call))
        };
        assert!(
            gated_next_line(
                "if ts.crop_moving {",
                "next.drag(&field, to, ts.aspect_lock);"
            ),
            "选框拖动必须紧跟在 crop_moving 门后（门掉了＝绘制工具也会挪框）"
        );
        assert!(
            gated_next_line(
                "if cropping {",
                "next.release(&field, here, ts.aspect_lock);"
            ),
            "选框松手必须紧跟在 cropping 门后"
        );
        assert_eq!(
            draw_tools.matches("next.drag(").count(),
            1,
            "共享块里只该有一处选框拖动"
        );
        assert_eq!(
            draw_tools.matches("next.release(").count(),
            1,
            "共享块里只该有一处选框松手"
        );
    }

    /// 动作条十二颗：**第 0 颗是鼠标/选择**（二次编辑唯一入口，用户 2026-11-18 裁定排最前），
    /// 1..9 是八件绘制工具（框/箭头/直线/铅笔/序号/文字/马赛克/橡皮），
    /// 后三颗复制/保存/对勾——**对勾在最后**（用户 2026-11-17 裁定）。
    #[test]
    fn the_bar_lists_eight_tools_then_copy_save_check() {
        assert_eq!(BAR_ICONS.len(), 12);
        assert_eq!(BAR_ICONS[11], BarIcon::Check, "对勾必须排在最后");
        assert_eq!(BAR_ICONS[0], BarIcon::Select, "鼠标/选择必须排最前");
        assert_eq!(tool_of(BAR_ICONS[0]), Some(Tool::Select));
        for icon in &BAR_ICONS[..9] {
            assert!(tool_of(*icon).is_some(), "{icon:?} 必须是工具");
        }
        assert_eq!(tool_of(BAR_ICONS[5]), Some(Tool::Number));
        assert_eq!(tool_of(BAR_ICONS[6]), Some(Tool::Text));
        assert_eq!(tool_of(BAR_ICONS[7]), Some(Tool::Mosaic));
        assert_eq!(tool_of(BAR_ICONS[8]), Some(Tool::Eraser));
        for icon in &BAR_ICONS[9..] {
            assert!(tool_of(*icon).is_none(), "{icon:?} 是出口动作，不是工具");
        }
    }

    /// 工具手势与裁剪同一条换算：2× 屏上点 → 物理像素翻倍，出屏的点夹回屏内
    /// 也走同一条（119 的隐患正是把点坐标直接喂给物理像素的层函数）。
    #[test]
    fn tool_points_convert_through_the_same_scale_as_the_crop() {
        let field = main_screen();
        assert_eq!(
            point_to_px(field, pos2(100.0, 100.0)),
            Some((200.0, 200.0)),
            "2× 屏上 100 点必须是 200 像素"
        );
        assert_eq!(point_to_px(field, pos2(0.0, 0.0)), Some((0.0, 0.0)));
        assert_eq!(
            point_to_px(field, pos2(-5.0, 2000.0)),
            Some((0.0, 2160.0)),
            "出屏的点要夹回屏内再换算"
        );
    }

    /// 序号从 1 起、同轮接着数、新一轮回到 1（某截图工具 默认同口径）。
    #[test]
    fn the_serial_counter_starts_at_one_and_resets_each_round() {
        assert_eq!(ToolState::default().next_number, 1);
        let mut map = egui::util::IdTypeMap::default();
        let ts = ToolState {
            next_number: 5,
            ..ToolState::default()
        };
        map.insert_temp(tool_key(1), (10_u64, ts));
        assert_eq!(
            load_tool_state(&map, 1, 10).next_number,
            5,
            "同一轮要接着数"
        );
        assert_eq!(
            load_tool_state(&map, 1, 11).next_number,
            1,
            "新一轮必须从 1 起"
        );
    }

    /// 文字落层只走 commit 这一条：落完输入即关；空白不落、输入也关。
    /// 字体读不出的机器上自动跳过（与 ice-vision 字体用例同一个门槛）。
    #[test]
    fn committing_text_input_stamps_once_and_closes_the_input() {
        let Ok(_m) = FileMetrics::open() else { return };
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0)),
            vec2(200.0, 100.0),
        );
        let objects = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
        let mut ts = ToolState {
            tool: Some(Tool::Text),
            text_input: Some((pos2(10.0, 10.0), "你好".to_string())),
            ..ToolState::default()
        };
        commit_text_input(&mut ts, &objects, field);
        assert!(ts.text_input.is_none(), "落完输入必须关掉");
        assert_eq!(objects.lock().unwrap().revision, 1, "落一件加一");
        let mut ts2 = ToolState {
            tool: Some(Tool::Text),
            text_input: Some((pos2(10.0, 10.0), "   ".to_string())),
            ..ToolState::default()
        };
        commit_text_input(&mut ts2, &objects, field);
        assert!(ts2.text_input.is_none(), "空白也要关输入");
        assert_eq!(objects.lock().unwrap().revision, 1, "空白不许落层");
    }

    /// **二次编辑走就地**：`editing_text` 指着一件已存在的文字时，commit 改内容不新建，
    /// 件数与位置不动、撤销能找回旧内容（用户 2026-11-18："选中后再点就是编辑"）。
    #[test]
    fn editing_an_existing_text_replaces_it_in_place() {
        let Ok(_m) = FileMetrics::open() else { return };
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0)),
            vec2(200.0, 100.0),
        );
        let objects = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
        {
            let mut ol = objects.lock().unwrap();
            ol.push(AnnoObject {
                shape: Shape::Text {
                    at: (20.0, 20.0),
                    text: "旧".to_string(),
                    font_size: 22.0,
                    color: PALETTE[0],
                },
                erased: vec![],
            });
        }
        let mut ts = ToolState {
            tool: Some(Tool::Text),
            selected: Some(0),
            editing_text: Some(0),
            text_input: Some((pos2(10.0, 10.0), "新内容".to_string())),
            ..ToolState::default()
        };
        commit_text_input(&mut ts, &objects, field);
        assert!(
            ts.text_input.is_none() && ts.editing_text.is_none(),
            "编辑完两头都关"
        );
        let ol = objects.lock().unwrap();
        assert_eq!(ol.objects.len(), 1, "就地改，不许多出一件");
        match &ol.objects[0].shape {
            Shape::Text { at, text, .. } => {
                assert_eq!(text, "新内容");
                assert_eq!(*at, (20.0, 20.0), "位置用原来那件的，不按输入框落点挪");
            }
            _ => unreachable!(),
        }
        drop(ol);
        // 撤销把旧内容找回来
        objects.lock().unwrap().undo();
        let ol = objects.lock().unwrap();
        match &ol.objects[0].shape {
            Shape::Text { text, .. } => assert_eq!(text, "旧", "一次编辑＝一条撤销"),
            _ => unreachable!(),
        }
    }

    /// **形状核查：工具手势全走 point_to_px 漏斗**，不许再有点坐标直喂层函数的旁路
    /// （119 隐患的根因；与互斥核查圈同一段代码）。
    #[test]
    fn every_tool_gesture_goes_through_the_pixel_funnel() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let from = body
            .find("ts.anchor = clamp_pt(here)")
            .expect("工具态那一支得有出处");
        let to = body
            .find("if ts != tool_before")
            .expect("工具态写回得有出处");
        let tool_branch = &body[from..to];
        assert!(
            tool_branch.contains("point_to_px(ann_field"),
            "工具手势的点必须经漏斗换成物理像素"
        );
        assert!(
            !tool_branch.contains("(ts.last.x, ts.last.y)"),
            "铅笔/橡皮不许把点坐标直接喂给层函数"
        );
        assert!(
            !tool_branch.contains("let (pa, pb) = ((a.x, a.y), (b.x, b.y))"),
            "松手落层不许把点坐标直接喂给层函数"
        );
    }

    /// **形状核查：工具态写回必须排在药丸开关之后**（D-44 的根因）。
    /// 写回抢在开关前面，拨动的结果存不进去，真机就是"工具按钮点了没反应"。
    #[test]
    fn the_tool_write_back_comes_after_the_bar_toggle() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let toggle = body
            .find("ts.tool = if ts.tool == Some(t)")
            .expect("药丸里得有工具开关");
        let write_back = body
            .find("if ts != tool_before")
            .expect("工具态写回得有出处");
        assert!(
            write_back > toggle,
            "写回必须在开关之后，不然开关结果存不进去"
        );
    }

    /// D-45：「已经有框」这一轮全屏幕共享——任一屏画了框就算有，新一轮回到没有。
    /// 拿真存储走一遍，不抄读法。
    #[test]
    fn the_any_selection_flag_is_round_scoped_and_shared_across_screens() {
        let ctx = egui::Context::default();
        assert!(!any_selection(&ctx, 10), "新一轮开始没有框");
        mark_selection(&ctx, 10);
        assert!(any_selection(&ctx, 10), "任一屏画了框，这一轮就算有框");
        assert!(!any_selection(&ctx, 11), "换轮回到没有框");
    }

    /// D-58：一轮**只许有一个选框**。另一块屏落定新框那一刻，先前那一格要作废——
    /// 两块屏各留一格时他在屏幕上看到两个框，而确认只交得出最近那一块（画着没交的那个是在说反话）。
    /// 归属那一格只认最新主人：同一块屏反复落定不许清掉自己，换轮回到没有归属。
    #[test]
    fn a_new_box_on_the_other_screen_voids_the_old_one() {
        let ctx = egui::Context::default();
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0)),
            Vec2::new(1920.0, 1080.0),
        );
        let first = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(100.0, 100.0), pos2(400.0, 300.0)),
        );
        let second = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(60.0, 80.0), pos2(260.0, 240.0)),
        );
        ctx.data_mut(|d| d.insert_temp(sel_key(1), (10_u64, first)));
        claim_box(&ctx, 10, 1);
        assert_eq!(boxed_screen(&ctx, 10), Some(1), "落定的那一块要记下");
        claim_box(&ctx, 10, 1);
        assert!(
            ctx.data(|d| load_selection(d, 1, 10)).rect.is_some(),
            "同一块屏反复落定不许清掉自己"
        );

        ctx.data_mut(|d| d.insert_temp(sel_key(2), (10_u64, second)));
        claim_box(&ctx, 10, 2);
        assert!(
            ctx.data(|d| load_selection(d, 1, 10)).rect.is_none(),
            "另一块屏落定新框，旧那一格必须空掉"
        );
        assert_eq!(boxed_screen(&ctx, 10), Some(2), "归属跟着换到最新那一块");
        assert_eq!(boxed_screen(&ctx, 11), None, "换轮回到没有归属");
        mark_selection(&ctx, 10);
        assert!(
            any_selection(&ctx, 10),
            "作废另一格不影响「已经有框」那一格（D-45 的认窗闸门照旧关着）"
        );
    }

    /// D-58 的时机改判（用户 2026-12-07 逐字："只要在别的地方开始选框就消除之前的"，
    /// 先前那版是"新的框选完成后才消除"）：**起笔**那一帧就该把另一块屏那一格挪走，
    /// 与同屏 [`Selection::press`] 同一个时机。押而不删：抬手判成单击时原样还回去，
    /// 框真落定了才丢掉——一次手抖不许吃掉他刚在另一块屏框好的框。拿真存储走一遍，不抄读法。
    #[test]
    fn the_other_screen_gives_up_its_box_at_press_and_gets_it_back_on_a_tap() {
        let ctx = egui::Context::default();
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1200.0)),
            Vec2::new(1920.0, 1200.0),
        );
        let left = Selection::from_rect(
            &field,
            Rect::from_min_max(pos2(120.0, 90.0), pos2(520.0, 410.0)),
        );
        ctx.data_mut(|d| d.insert_temp(sel_key(1), (20_u64, left)));
        claim_box(&ctx, 20, 1);

        // ① 右屏起笔：左屏那一格当场挪走，归属换到手上这块
        hand_over_box(&ctx, 20, 2);
        assert!(
            ctx.data(|d| load_selection(d, 1, 20)).rect.is_none(),
            "另一块屏一起笔，旧框当场就没（不等抬手）"
        );
        assert_eq!(boxed_screen(&ctx, 20), Some(2), "归属跟着起笔这块屏走");
        assert!(
            ctx.data(|d| d.get_temp::<(u8, Selection)>(handover_key(20)))
                .is_some(),
            "押走的那一份要留着，单击时还得还回去"
        );

        // ② 判成单击 ⇒ 原样还回来，归属跟着回去
        give_back_box(&ctx, 20);
        let back = ctx.data(|d| load_selection(d, 1, 20));
        assert_eq!(
            back.rect, left.rect,
            "还回来的是原来那个框，尺寸位置都不许变"
        );
        assert_eq!(boxed_screen(&ctx, 20), Some(1), "归属回到还回来那一块");
        assert!(
            ctx.data(|d| d.get_temp::<(u8, Selection)>(handover_key(20)))
                .is_none(),
            "还完押着的格子要清空，不许留第二份"
        );

        // ③ 框真落定 ⇒ 押着的丢掉，不回还
        hand_over_box(&ctx, 20, 2);
        drop_held_box(&ctx, 20);
        give_back_box(&ctx, 20);
        assert!(
            ctx.data(|d| load_selection(d, 1, 20)).rect.is_none(),
            "新框落定后另一块屏不许死灰复燃"
        );

        // ④ 同一块屏反复起笔不许把自己押没（手上有框时那一按是拖角／挪框，压根不调用这条）
        hand_over_box(&ctx, 20, 2);
        assert_eq!(boxed_screen(&ctx, 20), Some(2), "主人没换，归属不动");

        // ⑤ 换轮回没有：押着的、归属都跟着新一轮清干净
        assert_eq!(boxed_screen(&ctx, 21), None, "换轮回到没有归属");
        assert!(
            ctx.data(|d| d.get_temp::<(u8, Selection)>(handover_key(21)))
                .is_none(),
            "换轮不许读到上一轮押着的那一份"
        );
    }

    /// 形状核查：起笔顶掉与抬手还框这两步必须真接在手势上——
    /// 押在 [`Selection::press`] **之前**（那一步会把旧值押进 `previous`，之后读到的永远是新起点），
    /// 还/丢接在抬手判定那条 `if` 上。写反顺序或漏掉还框，测试①②那种读数在真机上就是"框没了回不来"。
    #[test]
    fn the_press_takeover_and_the_release_give_back_are_wired_into_the_gesture() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let hand = body
            .find("hand_over_box(&root, frozen_id, display)")
            .expect("起笔要有顶掉那一步");
        let press = body
            .find("next.press(&field, here, HANDLE_RADIUS)")
            .expect("选区态起笔得在这儿");
        assert!(
            hand < press,
            "押另一格必须排在 press 之前，press 之后手上已是新起点"
        );
        assert!(
            body.contains("drop_held_box(&root, frozen_id)"),
            "框落定那一支要丢掉押着的那份"
        );
        assert!(
            body.contains("give_back_box(&root, frozen_id)"),
            "判成单击那一支要把押着的那份还回去"
        );
    }

    /// D-59（用户 2026-12-07 原话："我在某个智能识别的窗口里框选，结果截图成了这个窗口"）：
    /// 亮窗直选**只认真单击**。真机那一笔是 0.384 秒拖出一大块（同轮对照读数
    /// `块=788.5点 按住=0.570秒 → 框选`），旧判据只问"按住 < 0.5 秒"、没问手上下拖出的块有多大，
    /// 于是那一笔被吞成整窗。判据与抬手还框**共用一条**（[`counts_as_single_click`]），
    /// 2026-11-23 他点过的那两格（几乎没挪动、0.25 秒内的快速甩动）仍照旧直选。
    #[test]
    fn a_deliberate_box_drag_is_never_taken_as_the_whole_window() {
        let wr = Rect::from_min_max(pos2(0.0, 31.0), pos2(1920.0, 1016.0));
        let here = pos2(1100.0, 700.0);

        // ① 他真机那一笔：利落的一大块 ⇒ 是框选，不许直选整窗
        assert!(
            !window_take_on_release(0.384, 788.5, here, wr),
            "拖出一大块就不是单击（这条红＝判据又退回只看时长）"
        );
        assert!(
            !window_take_on_release(0.30, 300.0, here, wr),
            "三百点的块同样算框选"
        );
        // ② 真单击照旧：几乎没挪动，快慢都直选（2026-11-23 第一格）
        assert!(
            window_take_on_release(0.10, 6.0, here, wr),
            "啪一下仍要选到整窗"
        );
        assert!(
            window_take_on_release(0.90, 20.0, here, wr),
            "点得慢但没拖出块，仍是单击"
        );
        // ③ 快速甩动那一档（2026-11-23 第二格）：≤0.25 秒且块 ≤120 点仍算单击
        assert!(
            window_take_on_release(0.20, 110.0, here, wr),
            "顺手一按甩出的小块仍算单击"
        );
        assert!(
            !window_take_on_release(0.10, 160.0, here, wr),
            "块大到像是有意裁一块，甩得再快也不许吞成整窗"
        );
        // ④ 单击也得人还在那扇窗附近：滑出 48 点容差之外不直选
        assert!(
            !window_take_on_release(0.10, 6.0, pos2(1900.0, 1400.0), wr),
            "抬手已经离那扇窗很远，不许按它直选"
        );
        // ⑤ 两处问的是同一条判据（直选红／还框绿这种分叉就是各写一套数写出来的）
        assert!(
            !counts_as_single_click(0.384, 788.5),
            "同一笔在两条路里判得一样"
        );
        assert!(
            counts_as_single_click(0.10, 6.0),
            "同一笔在两条路里判得一样"
        );
    }

    /// 形状核查：这条改判必须真接在抬手那一段上——旧的"按住 < 0.5 秒"那条**不许留着**，
    /// 48 点容差只有一处出处，且抬手那一句必须把**手上块的尺寸**报进判据（漏掉它＝改判白做：
    /// 行为测试照样绿，因为红的是接线不是数字）。
    #[test]
    fn the_window_take_asks_the_shared_click_criterion_at_release() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        assert!(
            !body.contains("held < 0.5"),
            "抬手直选不许再自己写一条时长判据，必须走 counts_as_single_click"
        );
        assert_eq!(
            body.matches("expand(48.0)").count(),
            1,
            "那 48 点容差只能有一处出处"
        );
        assert!(
            body.contains("let box_side = next.rect.map_or(0.0"),
            "抬手要先量出手上那块有多大"
        );
        assert!(
            body.contains("window_take_on_release(held as f32, box_side, here, wr)"),
            "量的那个尺寸必须报进直选判据，少一个参数就退回成'只看时长'"
        );
        assert!(
            body.contains("let tap = counts_as_single_click(held_sec, side)"),
            "抬手还框那一支要问同一条判据，两条路不许各写一套数"
        );
    }

    /// 形状核查：认窗的两个出口——悬停高亮与单击截整窗——都必须问这一轮的
    /// 「已经有框」标记（D-45：A 屏画了框，B 屏不许再认、更不许单击截走）。
    #[test]
    fn both_window_recognition_gates_ask_the_round_flag() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let n = body.matches("!any_selection(&root, frozen_id)").count();
        assert!(n >= 2, "悬停高亮与单击截整窗两处都要问标记，只找到 {n} 处");
    }
    /// REQ-002：多行输入框的宽度与落点都必须在屏内——**长行不许自动折行**（宽度给足），
    /// 多行不许跑出屏（太靠下就整块上移），而且只挪位置、不改字号不吞行数。
    #[test]
    fn the_multiline_input_box_stays_inside_the_screen() {
        let screen = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0));
        // 宽**跟着内容**（用户 2026-11-19：不该一上来就有一个超出选框的框）：
        // 内容 1000 点 ⇒ 给 1000＋一条光标位，而不是把屏剩下的一整条都占掉。
        assert_eq!(input_width(1000.0, 100.0, screen), 1024.0);
        // 空着（内容量到 0）＝一个光标宽的最小框（18＝一个光标＋外框左右内边距，用户
        // 2026-12-03 口径），不再横跨整屏，更不许回到"空着按提示语量"的老算法。
        assert_eq!(
            input_width(0.0, 100.0, screen),
            MIN_INPUT_W,
            "空着＝一个光标宽的最小框（提示语不占宽）"
        );
        // 单调：字越长框越宽（这就是"根据输入情况变动"）。
        assert!(input_width(60.0, 100.0, screen) < input_width(240.0, 100.0, screen));
        // 上限夹在"从落点到屏右缘"：比屏还宽的一行不许探出屏，也不许给成 0 或负。
        assert_eq!(
            input_width(1900.0, 100.0, screen),
            screen.max.x - 100.0 - 8.0
        );
        assert_eq!(
            input_width(500.0, 1915.0, screen),
            MIN_INPUT_W,
            "贴右缘也给下限，不许给成 0 或负"
        );
        // 落点 y：单行且靠上 ⇒ 原样不动
        let at = pos2(100.0, 200.0);
        assert_eq!(
            clamp_editor_y(at.y, 1.0 * 20.0 * 1.25 + 8.0, screen),
            at.y,
            "装得下就不挪"
        );
        // 落点：贴着底缘写很多行 ⇒ 整块往上挪，且挪完底部不越界
        let low = pos2(100.0, 1070.0);
        let est_h = 8.0 * 20.0 * 1.25 + 8.0;
        let moved_y = clamp_editor_y(low.y, est_h, screen);
        assert!(moved_y < low.y, "该往上挪");
        assert!(moved_y + est_h <= screen.max.y + 0.001, "挪完不许还探出屏");
        assert!(moved_y >= screen.min.y, "也不许挪到屏上面去");
        // 行数再多也不越界（夹到屏顶为止，而不是把行吞掉）
        let many_y = clamp_editor_y(1070.0, 200.0 * 20.0 * 1.25 + 8.0, screen);
        assert!(many_y >= screen.min.y, "极端行数夹在屏顶");
    }

    /// 用户 2026-12-03 口径（照别家的做法）：**空编辑框只有一个光标宽、随输入变宽**。
    /// 病因：量宽把每一行与提示语"输入文字，回车换行"链在一起取最宽 ⇒ 空框＝一句提示
    /// 那么宽（约 130pt）。现在量宽只看用户敲的行（[`input_text_width`]，提示语不算），
    /// 下限 18＝一个光标（约 2pt）＋外框左右内边距各 8。真控件探针的准备照 225 那条
    /// （`the_editor_puts_the_first_line_where_the_object_inks_it`）：应用字体、跑两帧
    /// （首帧建字体清单），20pt 字体各量一遍。
    #[test]
    fn the_empty_editor_is_one_caret_wide_and_grows_with_typing() {
        let Some(fonts) = crate::fonts::definitions() else {
            // 不是 macOS／这台机器没有黑体文件：没得装就不该硬失败（同 fonts.rs 的口径）
            return;
        };
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        ctx.set_pixels_per_point(2.0);
        let frame_input = |time: f64| egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 900.0))),
            time: Some(time),
            ..Default::default()
        };
        // 字体清单要到第一帧才建起来（egui 的 "No fonts available until first call"）
        ctx.run_ui(frame_input(0.0), |_ui| {})
            .drop_without_applying_deltas();
        let font = egui::FontId::proportional(20.0);
        let bounds = Rect::from_min_max(pos2(0.0, 0.0), pos2(1920.0, 1080.0));
        // 第二帧才取读数（同 225 探针的口径）
        let mut out = ctx.run_ui(frame_input(0.016), |ui| {
            // ① 空文本量到 0：提示语不算宽，量宽只认用户敲的字。
            assert_eq!(ui.fonts_mut(|f| input_text_width("", &font, f)), 0.0);
            // ② 多行取最宽行："一\n二二" 量出来＝"二二"那一行用同一字体单独量的宽。
            let expect = ui.fonts_mut(|f| {
                f.layout_no_wrap("二二".to_owned(), font.clone(), egui::Color32::WHITE)
                    .size()
                    .x
            });
            let got = ui.fonts_mut(|f| input_text_width("一\n二二", &font, f));
            assert!(
                (got - expect).abs() <= 0.01,
                "多行量宽要取最宽那一行：got {got} expect {expect}"
            );
            // ③ 空框＝一个光标宽：下限 18（一个光标约 2pt＋外框左右内边距各 8）。
            assert_eq!(
                input_width(0.0, 100.0, bounds),
                18.0,
                "空框只有一个光标宽，不许回到 64 的老下限"
            );
            // ④ 打一个字就长一截：框宽 ≥ 一个字（20pt）＋字后那条光标位 CURSOR_SLACK。
            let one = input_width(
                ui.fonts_mut(|f| input_text_width("一", &font, f)),
                100.0,
                bounds,
            );
            assert!(
                one + 0.01 >= 20.0 + CURSOR_SLACK,
                "打一个字框要长过 20pt 字宽＋光标位：{one}"
            );
        });
        std::mem::take(&mut out.shapes);
        out.drop_without_applying_deltas();
    }

    /// 形状核查（用户 2026-12-03 口径防回退）：量宽不许再把提示语链进去，编辑框不许再挂
    /// 提示语（`hint_text(INPUT_HINT)`／`INPUT_HINT` 都不许再出现）；空框下限锁在
    /// `const MIN_INPUT_W: f32 = 18.0`——一个光标（约 2pt）＋外框左右内边距各 8。
    #[test]
    fn the_editor_width_never_measures_the_hint_again() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let tight: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        assert!(
            !tight.contains("hint_text(INPUT_HINT)"),
            "编辑框不许再挂提示语（空框只有一个光标宽，2026-12-03）"
        );
        assert!(
            !tight.contains("INPUT_HINT"),
            "提示语不许再进量宽链：空框不许被一句提示撑开（2026-12-03）"
        );
        assert!(
            tight.contains("constMIN_INPUT_W:f32=18.0"),
            "空框下限必须是 18＝一个光标（约 2pt）＋外框左右内边距各 8，不许回 64"
        );
    }

    /// REQ-005：二次编辑**保留换行**——回填三行、改成中间那行，落回去还是三行；
    /// 撤销退回原来的三行。把多行压成一行是本包最容易犯的一种错。
    #[test]
    fn re_editing_keeps_the_line_breaks() {
        let Ok(_m) = FileMetrics::open() else { return };
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(200.0, 100.0)),
            vec2(200.0, 100.0),
        );
        let objects = std::sync::Arc::new(std::sync::Mutex::new(ObjectList::new()));
        {
            let mut ol = objects.lock().unwrap();
            ol.push(AnnoObject {
                shape: Shape::Text {
                    at: (20.0, 20.0),
                    text: "第一行\n\n第三行".to_string(),
                    font_size: 20.0,
                    color: PALETTE[0],
                },
                erased: vec![],
            });
        }
        // 编辑器里是改过中间那行的三行内容（空行仍在）
        let mut ts = ToolState {
            tool: Some(Tool::Text),
            selected: Some(0),
            editing_text: Some(0),
            text_input: Some((pos2(10.0, 10.0), "第一行\n\n改过的第三行".to_string())),
            ..ToolState::default()
        };
        commit_text_input(&mut ts, &objects, field);
        let ol = objects.lock().unwrap();
        assert_eq!(ol.objects.len(), 1, "就地改，不许多出一件");
        match &ol.objects[0].shape {
            Shape::Text { text, at, .. } => {
                assert_eq!(text, "第一行\n\n改过的第三行", "换行必须原样保留");
                assert_eq!(*at, (20.0, 20.0), "位置不许按输入框落点挪");
            }
            _ => unreachable!(),
        }
        drop(ol);
        objects.lock().unwrap().undo();
        match &objects.lock().unwrap().objects[0].shape {
            Shape::Text { text, .. } => assert_eq!(text, "第一行\n\n第三行", "撤销退回原三行"),
            _ => unreachable!(),
        }
    }

    /// **形状核查（REQ-001/REQ-002）**：控件必须真的是多行，且回车那一格**不再抢着落字**
    /// ——否则 TextEdit 收不到回车，用户按了没反应（那正是这次要修的毛病）。
    #[test]
    fn enter_types_a_newline_and_the_control_is_multiline() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        // 文字标注那条**只许多行**。CHG-017 之后文件里还有一处合法的单行控件——
        // 药丸末段那两个像素输入格（一格一个整数，走 `size_cell`）——所以这里按"几处、在哪"判，
        // 不再一刀切禁止 singleline（一刀切会把合法的那一处也当成违规，或者反过来让人加回单行版）。
        assert_eq!(
            body.matches("egui::TextEdit::multiline").count(),
            1,
            "文字标注的输入控件只许这一处，且必须是多行"
        );
        assert!(
            body.contains("egui::TextEdit::multiline(text)"),
            "输入控件必须是多行"
        );
        let singleline = body.matches("egui::TextEdit::singleline").count();
        assert!(
            singleline <= 1,
            "单行只许出现在宽高那两格共用的 `size_cell` 里（一处），现在 {singleline} 处"
        );
        if singleline == 1 {
            let at = body
                .find("egui::TextEdit::singleline")
                .expect("上面数过一定有");
            let from = body[..at]
                .rfind("fn size_cell(")
                .expect("单行控件必须在 size_cell 里");
            let to = body[at..].find("\n}").map(|d| at + d).unwrap_or(body.len());
            assert!(
                !body[from..to].contains("multiline"),
                "宽高那两格与文字标注必须分属两支函数，混在一处就会两边口径互相带跑"
            );
        }
        let enter_from = body
            .find("key: egui::Key::Enter,")
            .expect("回车那一格得有出处");
        let enter_to = body[enter_from..]
            .find("egui::Event::Key")
            .map(|d| enter_from + d)
            .expect("回车格后面还有别的键分支");
        let enter_arm = &body[enter_from..enter_to];
        assert!(
            !enter_arm.contains("commit_text_input("),
            "回车不许再落字（现在它是换行，落字交给失焦三条路径）"
        );
        assert!(
            enter_arm.contains("if ts.text_input.is_some() || ts.size_focused {"),
            "文字输入或宽高格拿着焦点时，回车要整格什么都不做，把事件交给控件自己"
        );
    }

    /// 缺陷 D-56（用户 2026-12-03 真机："太小的时候不能直接拖动，不好选中空白处，
    /// 一般都成了拖动改变形状"）：12×12 的小框，四个角的 9pt 抓取圈把整个本体盖住，
    /// 怎么按都先中控制点。规则：离控制点 ≤ 容差 **且** 离落墨盒中心 > 同一个容差才抢，
    /// 否则归本体拖动。这条用 1.0× 屏写（用户真机在线两屏都是 1.0×）：命中容差 8 是
    /// **物理像素**，2× 下 12pt 框的正中离描边 12px、本来就点不中本体——那是命中那半截的
    /// 既有口径，不归这一笔管。
    #[test]
    fn a_tiny_object_drags_when_pressed_in_its_middle() {
        // 1.0× 屏：点＝像素，每条距离都一眼可核
        let field = Field::new(
            Rect::from_min_max(pos2(0.0, 0.0), pos2(800.0, 800.0)),
            vec2(800.0, 800.0),
        );
        // 12×12 的小框（40..52），已选中
        let tiny = objects_with(Shape::Rect {
            a: (40.0, 40.0),
            b: (52.0, 52.0),
            width: 2.0,
            color: PALETTE[0],
            style: LineStyle::Solid,
        });
        // ① 按在本体正中（(46,46)）：离左上角控制点 8.49pt ≤9，旧判据会抢去改形——
        //    但这一点离落墨盒中心是 0，按新判据必须归拖动。
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &tiny, field, pos2(46.0, 46.0), Tool::Select),
            "小框正中那一按要被抓取路径接住（返回 true），不许落空去画新的"
        );
        assert!(
            ts.resize_cp.is_none(),
            "按在小框正中＝按在本体中段：离中心不够远，不许抢控制点改形（D-56 的本意）"
        );
        assert_eq!(
            ts.moving,
            Some(0),
            "小框正中那一按必须是整体拖动这一件（moving=0），用户才能把太小的框拖走"
        );
        // ② 同一件，按在左上角**外侧** 2pt（(38,40)）：小框角到中心只有 8.49pt，
        //    本体内角附近离中心都 ≤9（新判据归拖动），要改形只能按在角外——
        //    这一点离角 2pt ≤9、离中心 10pt >9，必须抢控制点。
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &tiny, field, pos2(38.0, 40.0), Tool::Select),
            "角外的这一按也在抓取半径内，仍要走抓取路径，不许掉进画新框"
        );
        assert_eq!(
            ts.resize_cp,
            Some(0),
            "离左上角控制点 2pt 且离中心够远＝真要改角，resize_cp 必须是 0"
        );
        assert!(
            ts.moving.is_none(),
            "抢了控制点就不许同时进整体拖动，两态互斥"
        );

        // ③ 200×3 的长直线：按在中段（(140,41.5)，离两端各 ~100pt）必须拖动。
        let line = objects_with(Shape::Line {
            a: (40.0, 40.0),
            b: (240.0, 43.0),
            width: 2.0,
            color: PALETTE[0],
            style: LineStyle::Solid,
        });
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &line, field, pos2(140.0, 41.5), Tool::Select),
            "长线中段要被抓取路径接住"
        );
        assert!(
            ts.resize_cp.is_none() && ts.moving == Some(0),
            "长线中段离两端点都 ~100pt、离中心近：必须是拖动，不许误中端点改形"
        );
        // ④ 同一条线，按在离左端点 3pt（(43,40)）：离端点近且离中心 ~97pt，照旧抢端点改形。
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &line, field, pos2(43.0, 40.0), Tool::Select),
            "端点旁 3pt 在抓取半径内，仍要走抓取路径"
        );
        assert_eq!(
            ts.resize_cp,
            Some(0),
            "长线端点那一按必须抢端点（cp 0）改形：新判据不许把长线的改形手感也改没了"
        );

        // ⑤⑥ 100×80 的正常大框：行为与改前完全相同——本体上离角远的那一按拖动、
        // 角旁 2pt 改形（防回归）。按点取**上边中段内侧 2pt**（(550,502)）：命中是按到描边的
        // 距离算的（容差 8px），几何正中离边 40pt、改前改后都点不中——那是命中那半截的
        // 既有口径，不归这一笔管；防回归要的是"本体上、离角远＝拖动"这一点。
        let big = objects_with(Shape::Rect {
            a: (500.0, 500.0),
            b: (600.0, 580.0),
            width: 2.0,
            color: PALETTE[0],
            style: LineStyle::Solid,
        });
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &big, field, pos2(550.0, 502.0), Tool::Select),
            "大框上边中段那一按要被抓取路径接住"
        );
        assert!(
            ts.resize_cp.is_none() && ts.moving == Some(0),
            "大框本体上离两角各 50pt 的那一按离四角都远于 9pt：一直是拖动，新判据不许改变这一点"
        );
        let mut ts = ToolState {
            tool: Some(Tool::Select),
            selected: Some(0),
            ..ToolState::default()
        };
        assert!(
            try_grab_own(&mut ts, &big, field, pos2(502.0, 500.0), Tool::Select),
            "大框左上角旁 2pt（本体内）在抓取半径内"
        );
        assert_eq!(
            ts.resize_cp,
            Some(0),
            "大框角旁那一按照旧改形：小对象放宽的判据不许殃及正常大小的对象"
        );
    }

    /// D-56 的源码形状核查：`grab_control_point` 必须真用落墨盒把关——函数体里要有
    /// `ink_box()`（取中心）与 `> tol_pt`（离中心严格大于**同一个入参容差**才抢）；
    /// 且除 9pt 那个数（`9.0`／`CP_TOL_PT` 名字）外不许出现别的数字字面量当容差——"不加新数字"。
    #[test]
    fn grab_control_point_checks_ink_center_with_the_same_tolerance() {
        let body = crate::system::implementation_lines(include_str!("selection.rs"));
        let at = body
            .find("fn grab_control_point(")
            .expect("grab_control_point 必须还在 selection.rs 里");
        let to = body[at..].find("\n}").map(|d| at + d).unwrap_or(body.len());
        let func = &body[at..to];
        assert!(
            func.contains("ink_box()"),
            "判据必须真的取落墨盒（ink_box）算中心：没有它，'离中心够远才抢'就是空话"
        );
        assert!(
            func.contains("> tol_pt"),
            "离中心这一判必须是严格大于**同一个入参容差**（> tol_pt）：不许另立一个数字"
        );
        // 扫函数体里的数字字面量：前一个字符是字母/数字/下划线的数字不算（那是 x0、y1 这类标识符）。
        let chars: Vec<char> = func.chars().collect();
        let mut literals: Vec<String> = Vec::new();
        let mut i = 0usize;
        while i < chars.len() {
            let is_literal_start = chars[i].is_ascii_digit()
                && (i == 0 || !(chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '_'));
            if is_literal_start {
                let start = i;
                while i < chars.len()
                    && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == '_')
                {
                    i += 1;
                }
                literals.push(chars[start..i].iter().collect());
            } else {
                i += 1;
            }
        }
        assert!(
            literals.iter().all(|lit| lit.as_str() == "9.0"),
            "函数体里出现数字字面量 {literals:?}：容差只许写 9.0（或用 CP_TOL_PT 这个名字），别的数字都算'加了新数字'"
        );
    }
}
