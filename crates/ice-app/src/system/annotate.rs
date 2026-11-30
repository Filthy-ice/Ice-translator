//! 标注层：冻结帧**物理像素**大小的透明 RGBA 光栅，工具往上落像素，橡皮按像素擦。
//!
//! 为什么是光栅不是矢量列表：橡皮要能"擦掉半条框、另半条还在"（用户 2026-11-17 原话
//! "难道不是截图上面加一个图层吗？这样橡皮不就能部分擦除了？"）。矢量列表只能整条删，
//! 落像素之后擦除就是 destination-out 笔刷，擦到哪块哪块透明，天然支持部分擦。
//!
//! 本模块**不碰 egui**：全是纯像素函数，无头测试直接断言落层形状。坐标一律是物理像素
//! （与冻结帧 `frame.image` 同尺寸），手势的点坐标由调用方拿真实 scale 换进来。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use ice_core::document::PixelRect;
use ice_vision::paint::{FileMetrics, draw_text};
use ice_vision::typeset::{Align, BlockPlan, LINE_HEIGHT_RATIO, Metrics, PlanKind, PlannedLine};
use image::RgbaImage;

/// 粗细三档（点）：细 / 中 / 粗。落层时乘那块屏的真实 scale 换成物理像素。
/// 默认中档；档位选择是运行态，不进 config（REQ-003）。
pub const THICKNESS: [f32; 3] = [2.0, 4.0, 7.0];

/// 序号标半径三档（点）：与粗细同一个档位读法（REQ-003）。默认中档。
pub const BADGE_RADIUS: [f32; 3] = [10.0, 14.0, 18.0];

/// 文字字号三档（点）。默认中档；与序号标共用粗细档位的运行态（REQ-003）。
pub const TEXT_SIZE: [f32; 3] = [14.0, 20.0, 28.0];

/// 马赛克块度（点）：默认一档（REQ-002）。落层乘 scale 换成物理像素块。
pub const MOSAIC_BLOCK_PT: f32 = 12.0;

/// 色板六色，**默认红在最前**（用户 2026-11-17 裁定"默认红+少量可选色"）。
pub const PALETTE: [[u8; 4]; 6] = [
    [220, 40, 40, 255],
    [240, 180, 20, 255],
    [40, 110, 220, 255],
    [40, 170, 80, 255],
    [245, 245, 245, 255],
    [20, 20, 20, 255],
];

// ── 旧像素引擎（CHG-016 T-002 起 app 已改走对象路径，不再调用这一套）───────────
// 暂留作两件事：① H1 逐像素回归的比对参照（render == 旧引擎落像素）；② 真机若报对象
// 路径有缺陷，可立刻退回接回这条老路（"新码留在仓里不接线"那条纪律）。用户确认对象路径
// 无误后，在 T-011 收口时连同其专属测试一并删除。在此之前标 allow(dead_code) 不参与 app 构建。
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PxRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[allow(dead_code)]
impl PxRect {
    fn bytes(self) -> usize {
        self.w as usize * self.h as usize * 4
    }
}

/// 一笔撤销的前像集合（REQ-001）。单击类工具一个 part；铅笔/橡皮一次拖拽累积多个 part
/// （每段落像素前先抄该段包围盒的前像），松手时整段算一条入栈。
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct UndoEntry {
    pub parts: Vec<(PxRect, RgbaImage)>,
}

#[allow(dead_code)]
impl UndoEntry {
    fn bytes(&self) -> usize {
        self.parts.iter().map(|(r, _)| r.bytes()).sum()
    }
}

/// 撤销栈双上限（REQ-001 / Q-003）：条数封 30、总字节封 64MB，超限从栈首丢最旧。
/// 一块 4K 整层约 33MB，整层快照 30 步就是 1GB 扛不住——所以只抄脏矩形前像，不快照整层。
pub const MAX_UNDO_ENTRIES: usize = 30;
#[allow(dead_code)]
pub const MAX_UNDO_BYTES: usize = 64 * 1024 * 1024;

/// 一层标注。`revision` 每落一笔加一：显示侧拿它判"要不要重传纹理"（照定格纹理那套缓存读法）。
/// 可克隆：确认截图时把层的所有权（像素＋撤销栈）clone 一份交给贴图（CHG-015 REQ-002），
/// 不借遮罩那扇随确认即清的 Arc。
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Layer {
    pub image: RgbaImage,
    pub revision: u64,
    /// 已入栈的撤销条（栈顶 = 最近一笔）。
    undo_stack: Vec<UndoEntry>,
    /// 正在拖的那一段（铅笔/橡皮）：松手前累积各段前像，松手整段算一条。`None` = 不在拖拽态，
    /// 此时每个落层入口自成一条入栈。
    pending: Option<Vec<(PxRect, RgbaImage)>>,
}

#[allow(dead_code)]
impl Layer {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            image: RgbaImage::new(width, height),
            revision: 0,
            undo_stack: Vec::new(),
            pending: None,
        }
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 开始一段拖拽（铅笔/橡皮按下时调）：此后各段落层的前像累积进 pending，不各自入栈。
    pub fn begin_stroke(&mut self) {
        self.pending = Some(Vec::new());
    }

    /// 结束一段拖拽（松手时调）：把累积的各段前像合成一条入栈。空段不入栈、不动 revision。
    pub fn end_stroke(&mut self) {
        if let Some(parts) = self.pending.take() {
            if !parts.is_empty() {
                self.push_entry(UndoEntry { parts });
            }
        }
    }

    /// 撤销最近一笔：弹栈顶，把各 part 前像逐像素贴回，bump revision。空栈返回 false 不动层。
    /// **倒序贴回**：各段前像抄的是"落这一段之前"的层，后段的前像里带着前段的墨；
    /// 正序贴会把前段的墨在重叠区贴回来，倒序让最早那段的空白前像最后盖上去才是真还原。
    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.undo_stack.pop() else {
            return false;
        };
        for (rect, before) in entry.parts.iter().rev() {
            for y in 0..rect.h {
                for x in 0..rect.w {
                    self.image
                        .put_pixel(rect.x + x, rect.y + y, *before.get_pixel(x, y));
                }
            }
        }
        self.touch();
        true
    }

    /// 抄一块包围盒的前像（f32 边界 → 夹到层内的整像素矩形）。落像素**之前**调。
    /// 零宽/零高（包围盒完全在层外）返回一个空 part，撤销时贴回零像素、无副作用。
    fn before_image(&self, bounds: (f32, f32, f32, f32)) -> (PxRect, RgbaImage) {
        let (w, h) = (self.image.width(), self.image.height());
        let x0 = (bounds.0.floor().max(0.0) as u32).min(w);
        let y0 = (bounds.1.floor().max(0.0) as u32).min(h);
        let x1 = (bounds.2.ceil().max(0.0) as u32).min(w);
        let y1 = (bounds.3.ceil().max(0.0) as u32).min(h);
        let (pw, ph) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let rect = PxRect {
            x: x0,
            y: y0,
            w: pw,
            h: ph,
        };
        let img = if pw == 0 || ph == 0 {
            RgbaImage::new(0, 0)
        } else {
            image::imageops::crop_imm(&self.image, x0, y0, pw, ph).to_image()
        };
        (rect, img)
    }

    /// 落一笔的前像入栈：拖拽态累积进 pending，否则自成一条。
    fn record(&mut self, part: (PxRect, RgbaImage)) {
        if part.0.w == 0 || part.0.h == 0 {
            return;
        }
        match self.pending.as_mut() {
            Some(parts) => parts.push(part),
            None => self.push_entry(UndoEntry { parts: vec![part] }),
        }
    }

    /// 入栈一条，双上限从栈首丢最旧直到放得下（单条本身就超限时仍入栈——那是唯一能撤的那笔）。
    fn push_entry(&mut self, entry: UndoEntry) {
        let new_bytes = entry.bytes();
        let mut total: usize = self.undo_stack.iter().map(UndoEntry::bytes).sum();
        while !self.undo_stack.is_empty()
            && (self.undo_stack.len() >= MAX_UNDO_ENTRIES || total + new_bytes > MAX_UNDO_BYTES)
        {
            let old = self.undo_stack.remove(0);
            total -= old.bytes();
        }
        self.undo_stack.push(entry);
    }

    /// 落层统一包装：先抄包围盒前像，再落像素，再入栈、bump revision。
    /// 八件工具里"无早退、无返回值"的那几件走它，快照逻辑只此一份（REQ-001）。
    fn stroke(&mut self, bounds: (f32, f32, f32, f32), paint: impl FnOnce(&mut RgbaImage)) {
        let part = self.before_image(bounds);
        paint(&mut self.image);
        self.record(part);
        self.touch();
    }

    /// 矩形框：a、b 是对角两点，四条边各落一条线。
    pub fn rect_stroke(&mut self, a: (f32, f32), b: (f32, f32), width: f32, color: [u8; 4]) {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let half = width / 2.0;
        self.stroke(segment_bounds(a, b, half), move |img| {
            for (p, q) in [
                ((x0, y0), (x1, y0)),
                ((x1, y0), (x1, y1)),
                ((x1, y1), (x0, y1)),
                ((x0, y1), (x0, y0)),
            ] {
                paint_segment(img, p, q, half, color);
            }
        });
    }

    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, color: [u8; 4]) {
        let half = width / 2.0;
        self.stroke(segment_bounds(a, b, half), move |img| {
            paint_segment(img, a, b, half, color);
        });
    }

    /// 带箭头的线：杆 + 两条头斜线。头的几何单独公开（[`arrow_head`]），
    /// 预览矢量与落层读同一份，拖的时候看到的箭头就是松手落下去的那个。
    pub fn arrow(&mut self, from: (f32, f32), to: (f32, f32), width: f32, color: [u8; 4]) {
        let half = width / 2.0;
        let [h1, h2] = arrow_head(from, to, width);
        // 包围盒要罩住杆与两条头斜线：取 from/to/h1/h2 四点的极值再外扩半宽。
        let bounds = (
            from.0.min(to.0).min(h1.0).min(h2.0) - half - 1.0,
            from.1.min(to.1).min(h1.1).min(h2.1) - half - 1.0,
            from.0.max(to.0).max(h1.0).max(h2.0) + half + 1.0,
            from.1.max(to.1).max(h1.1).max(h2.1) + half + 1.0,
        );
        self.stroke(bounds, move |img| {
            paint_segment(img, from, to, half, color);
            paint_segment(img, to, h1, half, color);
            paint_segment(img, to, h2, half, color);
        });
    }

    /// 铅笔：把拖过的点串成折线逐段落像素。
    pub fn pencil(&mut self, points: &[(f32, f32)], width: f32, color: [u8; 4]) {
        let half = width / 2.0;
        let bounds = points_bounds(points, half);
        let pts = points.to_vec();
        self.stroke(bounds, move |img| {
            for pair in pts.windows(2) {
                paint_segment(img, pair[0], pair[1], half, color);
            }
            if pts.len() == 1 {
                paint_segment(img, pts[0], pts[0], half, color);
            }
        });
    }

    /// 橡皮：destination-out 笔刷——只把已有的 alpha 往下减，不往上盖任何颜色。
    /// 擦过的地方变回透明，底下的冻结帧原样露出来；没擦到的笔画一个像素都不动。
    pub fn erase(&mut self, a: (f32, f32), b: (f32, f32), radius: f32) {
        self.stroke(segment_bounds(a, b, radius), move |img| {
            for_each_covered_pixel(img, a, b, radius, |img, x, y, cov| {
                let px = img.get_pixel_mut(x as u32, y as u32);
                px[3] = ((px[3] as f32) * (1.0 - cov)).round() as u8;
            });
        });
    }

    /// 序号标：实心圆 + 居中白数字（REQ-002）。数字走本机黑体光栅——与译文回填
    /// 同一支字体、同一条缺字形纪律，不联网、不引新字体依赖（停止条件 6）。
    pub fn number_badge(
        &mut self,
        center: (f32, f32),
        radius: f32,
        number: u32,
        color: [u8; 4],
        metrics: &FileMetrics,
    ) {
        let font_size = radius * 1.2;
        let line_h = metrics.line_height(font_size);
        let area = PixelRect::new(
            center.0 - radius,
            center.1 - line_h / 2.0,
            radius * 2.0,
            line_h,
        );
        // 包围盒罩住实心圆与居中数字两块：圆 center±radius、数字 area，取并集再外扩一格。
        let bounds = (
            (center.0 - radius - 1.0).min(area.x),
            (center.1 - radius - 1.0).min(area.y),
            (center.0 + radius + 1.0).max(area.right()),
            (center.1 + radius + 1.0).max(area.bottom()),
        );
        let label = number.to_string();
        self.stroke(bounds, move |img| {
            paint_segment(img, center, center, radius, color);
            stamp_line(
                img,
                area,
                &label,
                font_size,
                Align::Center,
                [255, 255, 255, 255],
                metrics,
            );
        });
    }

    /// 文字：落点起笔写一行（REQ-002）。空白不落、不 touch；返回缺字形数——
    /// 只交数不交内容（NFR-3）。
    pub fn text(
        &mut self,
        at: (f32, f32),
        text: &str,
        font_size: f32,
        color: [u8; 4],
        metrics: &FileMetrics,
    ) -> usize {
        let text = text.trim();
        if text.is_empty() {
            return 0;
        }
        let line_h = metrics.line_height(font_size);
        let width = metrics.text_width(text, font_size);
        let area = PixelRect::new(at.0, at.1, width.max(1.0), line_h);
        let part = self.before_image((
            area.x - 1.0,
            area.y - 1.0,
            area.right() + 1.0,
            area.bottom() + 1.0,
        ));
        let missing = stamp_line(
            &mut self.image,
            area,
            text,
            font_size,
            Align::Left,
            color,
            metrics,
        );
        self.record(part);
        self.touch();
        missing
    }

    /// 马赛克：拖区按块度盒式平均，从冻结背景取色、**不透明**写层（REQ-002）。
    /// 块格对齐区域左上角，一块一色——出来是像素化不是模糊（某截图工具「马赛克」档同读法）。
    /// 零宽/零高的区不落、不 touch。绘制本体抽到 [`mosaic_paint`]，与对象引擎共用一份。
    pub fn mosaic(&mut self, background: &RgbaImage, a: (f32, f32), b: (f32, f32), block: u32) {
        let (x0, x1) = (a.0.min(b.0).floor() as i64, a.0.max(b.0).ceil() as i64);
        let (y0, y1) = (a.1.min(b.1).floor() as i64, a.1.max(b.1).ceil() as i64);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let part = self.before_image((x0 as f32, y0 as f32, x1 as f32, y1 as f32));
        mosaic_paint(&mut self.image, background, a, b, block);
        self.record(part);
        self.touch();
    }
}

/// 马赛克盒式平均落像素本体（无 undo 副作用，纯绘制）：拖区按 block 分格，每格取
/// 背景 ∩ 拖区 ∩ 画布 的实际覆盖平均成不透明色写回 img。零宽/零高直接返回。
/// 像素 Layer 的 mosaic 与对象引擎的 render 共用这一份（H1 逐像素同源）。
fn mosaic_paint(
    img: &mut RgbaImage,
    background: &RgbaImage,
    a: (f32, f32),
    b: (f32, f32),
    block: u32,
) {
    let block = block.max(1) as i64;
    let (x0, x1) = (a.0.min(b.0).floor() as i64, a.0.max(b.0).ceil() as i64);
    let (y0, y1) = (a.1.min(b.1).floor() as i64, a.1.max(b.1).ceil() as i64);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (bw, bh) = (background.width() as i64, background.height() as i64);
    let (lw, lh) = (img.width() as i64, img.height() as i64);
    let mut cy = y0;
    while cy < y1 {
        let mut cx = x0;
        while cx < x1 {
            // 采样范围 = 块格 ∩ 拖区 ∩ 背景；边缘块按实际覆盖取平均
            let (sx0, sy0) = (cx.max(0), cy.max(0));
            let (sx1, sy1) = ((cx + block).min(x1).min(bw), (cy + block).min(y1).min(bh));
            if sx1 > sx0 && sy1 > sy0 {
                let mut sum = [0u64; 3];
                let mut n = 0u64;
                for y in sy0..sy1 {
                    for x in sx0..sx1 {
                        let p = background.get_pixel(x as u32, y as u32);
                        for c in 0..3 {
                            sum[c] += p[c] as u64;
                        }
                        n += 1;
                    }
                }
                let avg = image::Rgba([
                    (sum[0] / n) as u8,
                    (sum[1] / n) as u8,
                    (sum[2] / n) as u8,
                    255,
                ]);
                let (dx1, dy1) = ((cx + block).min(x1).min(lw), (cy + block).min(y1).min(lh));
                for y in sy0..dy1 {
                    for x in sx0..dx1 {
                        img.put_pixel(x as u32, y as u32, avg);
                    }
                }
            }
            cx += block;
        }
        cy += block;
    }
}

/// 涂抹式马赛克"这一格算被涂到"的半径：**唯一一处**定义。
/// 落墨那侧（`mosaic_brush_paint`）拿它判格中心，盒子那侧（`ink_box`）拿它推最外一圈被整块上墨的格。
pub fn mosaic_reach(width: f32, block: u32) -> f32 {
    width / 2.0 + (block.max(1) as f32) / 2.0
}

/// 被涂到的方块是**整块**上墨，方块对齐图层原点起算的 `block` 网格 → 落墨沿两个轴都停在格边界上。
/// 这里只按几何 AABB 推（格心离路径 ≤ reach 才上墨，故被涂到的格心必在 `[lo-reach, hi+reach]` 内），
/// 所以是**上界**：拐弯的笔迹会略松几个像素，但绝不少算。少算等于把墨裁在框外，那是 213 修掉的那个病。
fn mosaic_grid_box(bbox: (f32, f32, f32, f32), width: f32, block: u32) -> (f32, f32, f32, f32) {
    let (x0, y0, x1, y1) = bbox;
    let b = block.max(1) as f32;
    let reach = mosaic_reach(width, block);
    let span = |lo: f32, hi: f32| -> (f32, f32) {
        let first = ((lo - reach) / b - 0.5).ceil().max(0.0);
        let last = ((hi + reach) / b - 0.5).floor().max(first);
        (first * b, (last + 1.0) * b)
    };
    let (gx0, gx1) = span(x0, x1);
    let (gy0, gy1) = span(y0, y1);
    (gx0, gy0, gx1, gy1)
}

/// 涂抹式马赛克（用户 2026-11-18 要的画笔模式，对齐 某截图工具 画笔马赛克）：画笔轨迹经过的
/// block 网格方块，用背景的盒式平均填成不透明像素化块。判定"这格被涂到"＝格中心到笔刷折线的
/// 距离 ≤ [`mosaic_reach`]。方块对齐整幅网格，涂到哪打到哪、可连续涂抹。
fn mosaic_brush_paint(
    img: &mut RgbaImage,
    background: &RgbaImage,
    points: &[(f32, f32)],
    width: f32,
    block: u32,
) {
    if points.is_empty() {
        return;
    }
    let b = block.max(1) as i64;
    let (w, h) = (img.width() as i64, img.height() as i64);
    let (bw, bh) = (background.width() as i64, background.height() as i64);
    let reach = mosaic_reach(width, block);
    let covered = |cx: f32, cy: f32| -> bool {
        if points.len() == 1 {
            dist((cx, cy), points[0]) <= reach
        } else {
            points
                .windows(2)
                .any(|pw| dist_to_segment((cx, cy), pw[0], pw[1]) <= reach)
        }
    };
    let mut by = 0;
    while by < h {
        let mut bx = 0;
        while bx < w {
            let cx = bx as f32 + (b as f32) / 2.0;
            let cy = by as f32 + (b as f32) / 2.0;
            if covered(cx, cy) {
                let (sx0, sy0) = (bx.max(0), by.max(0));
                let (sx1, sy1) = ((bx + b).min(w).min(bw), (by + b).min(h).min(bh));
                if sx1 > sx0 && sy1 > sy0 {
                    let mut sum = [0u64; 3];
                    let mut n = 0u64;
                    for y in sy0..sy1 {
                        for x in sx0..sx1 {
                            let p = background.get_pixel(x as u32, y as u32);
                            for c in 0..3 {
                                sum[c] += p[c] as u64;
                            }
                            n += 1;
                        }
                    }
                    let avg = image::Rgba([
                        (sum[0] / n) as u8,
                        (sum[1] / n) as u8,
                        (sum[2] / n) as u8,
                        255,
                    ]);
                    let (dx1, dy1) = ((bx + b).min(w), (by + b).min(h));
                    for y in sy0..dy1 {
                        for x in sx0..dx1 {
                            img.put_pixel(x as u32, y as u32, avg);
                        }
                    }
                }
            }
            bx += b;
        }
        by += b;
    }
}

/// 单行文字落层：序号标的数字与文字工具共用这一条（同一支字体、同一条缺字形纪律）。
/// 计划只有一行，对齐与字色由调用方定；绘制走 ice-vision 现成的光栅，本模块不另起一套。
fn stamp_line(
    img: &mut RgbaImage,
    area: PixelRect,
    text: &str,
    font_size: f32,
    align: Align,
    color: [u8; 4],
    metrics: &FileMetrics,
) -> usize {
    let width = metrics.text_width(text, font_size);
    let plan = BlockPlan {
        kind: PlanKind::InPlace,
        font_size,
        lines: vec![PlannedLine {
            text: text.to_string(),
            width,
        }],
        align,
        degraded: false,
        text_color: image::Rgba(color),
        plate: None,
        area,
    };
    draw_text(img, &plan, metrics)
}

/// 箭头头长：**唯一一处**定义（`arrow_head` 用它定翼尖，`ink_box` 用它算翼尖伸出杆外侧多远）。
/// 随线宽走、有个下限——细线也得看得见箭头。
pub fn arrow_head_len(width: f32) -> f32 {
    (width * 4.0).max(12.0)
}

/// 箭头两条头斜线的落点（相对尖端 to）。杆方向的反向偏转 ±30°，头长随线宽走、
/// 有个下限——细线也得看得见箭头。预览与落层共用这一份几何。
pub fn arrow_head(from: (f32, f32), to: (f32, f32), width: f32) -> [(f32, f32); 2] {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return [to, to];
    }
    let (ux, uy) = (dx / len, dy / len);
    let head = arrow_head_len(width);
    let cos = 0.866_f32; // cos(30°)
    let sin = 0.5_f32;
    [
        (
            to.0 - head * (ux * cos - uy * sin),
            to.1 - head * (uy * cos + ux * sin),
        ),
        (
            to.0 - head * (ux * cos + uy * sin),
            to.1 - head * (uy * cos - ux * sin),
        ),
    ]
}

/// 把标注层按 alpha 盖进裁图：`x0/y0` 是裁区在整帧里的物理像素左上角。
/// **三出口（钉住/复制/保存）唯一的合成点**在 `state.rs::crop_selection` 调它，
/// 层外的像素一个都不许动（测试逐像素盯这条）。
pub fn composite_into(base: &mut RgbaImage, layer: &RgbaImage, x0: u32, y0: u32) {
    let w = base.width().min(layer.width().saturating_sub(x0));
    let h = base.height().min(layer.height().saturating_sub(y0));
    for y in 0..h {
        for x in 0..w {
            let src = layer.get_pixel(x0 + x, y0 + y);
            if src[3] == 0 {
                continue;
            }
            let dst = base.get_pixel_mut(x, y);
            blend_straight(dst, *src, 1.0);
        }
    }
}

/// straight-alpha 源色按覆盖率盖到目标像素上（目标也是 straight alpha，image crate 的约定）。
fn blend_straight(dst: &mut image::Rgba<u8>, src: image::Rgba<u8>, coverage: f32) {
    let sa = (src[3] as f32 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let oa = sa + da * (1.0 - sa);
    for c in 0..3 {
        let s = src[c] as f32 / 255.0;
        let d = dst[c] as f32 / 255.0;
        dst[c] = (((s * sa + d * da * (1.0 - sa)) / oa) * 255.0).round() as u8;
    }
    dst[3] = (oa * 255.0).round() as u8;
}

/// 一条线段按"像素中心到线段的距离"落覆盖率：距离在半宽内全盖，边缘半像素渐变，
/// 出来是抗锯齿的圆头线。框/直线/箭头/铅笔全走这一条，粗细与手感同源。
fn paint_segment(img: &mut RgbaImage, a: (f32, f32), b: (f32, f32), half: f32, color: [u8; 4]) {
    let src = image::Rgba(color);
    for_each_covered_pixel(img, a, b, half, |img, x, y, cov| {
        blend_straight(img.get_pixel_mut(x as u32, y as u32), src, cov);
    });
}

fn for_each_covered_pixel(
    img: &mut RgbaImage,
    a: (f32, f32),
    b: (f32, f32),
    radius: f32,
    mut f: impl FnMut(&mut RgbaImage, i32, i32, f32),
) {
    let min_x = (a.0.min(b.0) - radius - 1.0).floor() as i32;
    let max_x = (a.0.max(b.0) + radius + 1.0).ceil() as i32;
    let min_y = (a.1.min(b.1) - radius - 1.0).floor() as i32;
    let max_y = (a.1.max(b.1) + radius + 1.0).ceil() as i32;
    let (w, h) = (img.width() as i32, img.height() as i32);
    for y in min_y.max(0)..=max_y.min(h - 1) {
        for x in min_x.max(0)..=max_x.min(w - 1) {
            let d = dist_to_segment((x as f32 + 0.5, y as f32 + 0.5), a, b);
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                f(img, x, y, cov);
            }
        }
    }
}

fn dist_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let ab = (b.0 - a.0, b.1 - a.1);
    let ap = (p.0 - a.0, p.1 - a.1);
    let len2 = ab.0 * ab.0 + ab.1 * ab.1;
    let t = if len2 < 1e-9 {
        0.0
    } else {
        ((ap.0 * ab.0 + ap.1 * ab.1) / len2).clamp(0.0, 1.0)
    };
    let dx = p.0 - (a.0 + ab.0 * t);
    let dy = p.1 - (a.1 + ab.1 * t);
    (dx * dx + dy * dy).sqrt()
}

/// 一条线段（半径 radius 的圆头笔刷）落像素的包围盒，与 [`for_each_covered_pixel`] 的
/// 遍历范围同式（min−radius−1 .. max+radius+1），撤销前像照这块抄，一个像素不漏。
#[allow(dead_code)]
fn segment_bounds(a: (f32, f32), b: (f32, f32), radius: f32) -> (f32, f32, f32, f32) {
    (
        a.0.min(b.0) - radius - 1.0,
        a.1.min(b.1) - radius - 1.0,
        a.0.max(b.0) + radius + 1.0,
        a.1.max(b.1) + radius + 1.0,
    )
}

/// 一串点（铅笔折线）的包围盒：各点极值外扩半宽 + 一格。空串给一个零盒（不落像素）。
#[allow(dead_code)]
fn points_bounds(points: &[(f32, f32)], half: f32) -> (f32, f32, f32, f32) {
    let Some(first) = points.first() else {
        return (0.0, 0.0, 0.0, 0.0);
    };
    let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
    for &(x, y) in points {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    (
        x0 - half - 1.0,
        y0 - half - 1.0,
        x1 + half + 1.0,
        y1 + half + 1.0,
    )
}

// ── 对象模型引擎（CHG-016 T-001）──────────────────────────────────────────
// 事实源从"一层像素"换成"一组对象"：每件标注是带几何＋样式＋自身擦除痕迹的对象，
// 像素层降级为按对象列表重渲染的派生缓存。T-001 先立引擎与 render（上面那套像素 Layer
// 仍服务于现网，未接线前标 allow(dead_code)；T-002 把八件工具切到建对象、T-003 把撤销
// 切到对象快照后，本注释与 allow 移除、旧脏矩形前像那套删除）。
//
// 擦除是绑定到对象自身的透明痕迹（事实 18 用户实测：拖走被擦对象，缺口跟着挪）：
// render 逐件先画几何进临时 tile、再用该件 erased 对 tile 自身 destination-out 减 alpha，
// 最后合成进层——所以擦除天然随对象平移，且命中只看几何（REQ-004）。

/// 线样式四档（CHG-017 REQ-003）。段长不写死物理像素：以**粗细（已含屏幕 scale）**为基数生成，
/// 所以 2× 屏上段长自动翻倍，1× 与 2× 的视觉密度一致（design HYPOTHESIS 那条，W-17.1 真机复核）。
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum LineStyle {
    /// 实线：默认档，落墨必须与 CHG-016 现状逐像素相同（H1 回归，停止条件 3）
    Solid,
    /// 虚线：长实段 + 长空段
    Dashed,
    /// 点线：点 + 短空段
    Dotted,
    /// 长短划：长划、空、点、空 循环
    DashDot,
}

/// 一条线段按样式切成**实段子段**。Solid 原样返回一段（不多切一刀，逐像素与现状同）；
/// 零长段原样返回（点状落墨交给 paint_segment 的半宽铺成小方块）；模式序列是
/// [on, off, on, off…]，DashDot 是 [长划, 空, 点, 空]。
#[allow(dead_code)]
pub fn dash_segments(
    a: (f32, f32),
    b: (f32, f32),
    style: LineStyle,
    width: f32,
) -> Vec<((f32, f32), (f32, f32))> {
    let unit = width.max(2.0);
    let pattern: &[f32] = match style {
        LineStyle::Solid => return vec![(a, b)],
        LineStyle::Dashed => &[unit * 4.0, unit * 3.0],
        LineStyle::Dotted => &[unit, unit * 2.0],
        LineStyle::DashDot => &[unit * 6.0, unit * 2.0, unit, unit * 2.0],
    };
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.0 {
        return vec![(a, b)];
    }
    let (ux, uy) = (dx / len, dy / len);
    let at = |t: f32| (a.0 + ux * t, a.1 + uy * t);
    let mut out = Vec::new();
    let mut t = 0.0;
    let mut i = 0usize;
    while t < len {
        let seg = pattern[i % pattern.len()].min(len - t);
        if i % 2 == 0 {
            out.push((at(t), at(t + seg)));
        }
        t += seg;
        i += 1;
    }
    out
}

/// 一件标注对象的几何＋样式（坐标物理像素，样式存具体值不是档索引）。
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Shape {
    Rect {
        a: (f32, f32),
        b: (f32, f32),
        width: f32,
        color: [u8; 4],
        style: LineStyle,
    },
    Arrow {
        from: (f32, f32),
        to: (f32, f32),
        width: f32,
        color: [u8; 4],
        style: LineStyle,
    },
    Line {
        a: (f32, f32),
        b: (f32, f32),
        width: f32,
        color: [u8; 4],
        style: LineStyle,
    },
    Pencil {
        points: Vec<(f32, f32)>,
        width: f32,
        color: [u8; 4],
        style: LineStyle,
    },
    Serial {
        center: (f32, f32),
        radius: f32,
        number: u32,
        color: [u8; 4],
    },
    Text {
        at: (f32, f32),
        text: String,
        font_size: f32,
        color: [u8; 4],
    },
    Mosaic {
        points: Vec<(f32, f32)>,
        width: f32,
        block: u32,
    },
}

/// 橡皮对某件对象划过的擦除痕迹：画笔轨迹 / 矩形区两模式（对应 某截图工具 PathMode）。
/// 存的是绝对坐标，但随所属对象一起变换：平移跟着挪（事实 18），拖控制点改形／换大小档
/// 时按那份缩放一起走（见 `AnnoObject::remap_erased`）。
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum EraseStamp {
    Pen { points: Vec<(f32, f32)>, width: f32 },
    Rect { a: (f32, f32), b: (f32, f32) },
}

/// 一个标注对象：几何＋样式＋自身擦除痕迹。
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AnnoObject {
    pub shape: Shape,
    pub erased: Vec<EraseStamp>,
}

/// 对象列表＝标注唯一事实源。undo/redo 存对象快照（廉价：一组对象不是像素），
/// 取代像素层那套脏矩形前像（REQ-003）。next_serial 是"下一颗序号"的读数，
/// 落一颗时按画面上现存最大号归位，撤销/删掉某颗不会留下断号。
///
/// 侧车落盘只写前三样（REQ-006 口径：撤销栈是**这一轮**的编辑史，重启后接着撤销
/// 到上一轮并不存在，所以 `skip`）；读回来的列表撤销栈是空的。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ObjectList {
    pub objects: Vec<AnnoObject>,
    pub revision: u64,
    pub next_serial: u32,
    #[serde(skip, default)]
    undo: Vec<Vec<AnnoObject>>,
    #[serde(skip, default)]
    redo: Vec<Vec<AnnoObject>>,
}

// 引擎已在遮罩接上线，所以不再整块标 dead：谁真没人调，让编译器点名（个别
// 等档口的件自己带 allow，见 `erase_rect`）。
impl ObjectList {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            revision: 0,
            next_serial: 1,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// 突变前压一份快照；新突变清空 redo（标准语义）；条数封 30（对象快照廉价，无字节上限）。
    fn snapshot(&mut self) {
        self.undo.push(self.objects.clone());
        if self.undo.len() > MAX_UNDO_ENTRIES {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// 建一个对象（八件落墨工具松手/单击时调）：压快照 → 入列表 → bump revision。
    pub fn push(&mut self, obj: AnnoObject) {
        self.snapshot();
        self.objects.push(obj);
        self.touch();
    }

    /// 画面上现存序号的最大值往后一位：一件没有则回到 1。
    /// 撤销/删除会把某颗 Serial 从列表里拿走，计数器必须按**列表现状**归位，
    /// 否则撤销掉 ② 再落一颗就成了 ③——一串标号中间留个断号。
    fn serial_frontier(&self) -> u32 {
        self.objects
            .iter()
            .filter_map(|o| match &o.shape {
                Shape::Serial { number, .. } => Some(*number),
                _ => None,
            })
            .max()
            .map_or(1, |max| max + 1)
    }

    /// 序号标：建 Serial 并把 next_serial 跟着画面上最大号归位（默认从 1 起，CHG-014 行为）。
    pub fn push_serial(&mut self, center: (f32, f32), radius: f32, color: [u8; 4]) {
        let number = self.serial_frontier();
        self.next_serial = number + 1;
        self.push(AnnoObject {
            shape: Shape::Serial {
                center,
                radius,
                number,
                color,
            },
            erased: Vec::new(),
        });
    }

    /// 橡皮画笔：把这段轨迹作为擦除痕迹追加到**笔刷压到的每个对象**上（一次调用＝一条快照）。
    /// 没压到任何对象则什么都不做（不空压快照）。痕迹是绝对坐标，随对象平移/改形一起挪。
    pub fn erase_pen(&mut self, points: Vec<(f32, f32)>, width: f32) {
        let idxs = self.crossed(|o| o.crossed_by_pen(&points, width));
        if idxs.is_empty() {
            return;
        }
        self.snapshot();
        for i in idxs {
            self.objects[i].erased.push(EraseStamp::Pen {
                points: points.clone(),
                width,
            });
        }
        self.touch();
    }

    /// 橡皮矩形：把矩形区作为擦除痕迹追加到压到的每个对象上。
    ///
    /// 现网遮罩只给画笔那一种擦法（`selection.rs` 松手那一下走 `erase_pen`），矩形区还在
    /// 等它的工具档——引擎先备着，别拿"能用"当已交付。
    #[allow(dead_code)]
    pub fn erase_rect(&mut self, a: (f32, f32), b: (f32, f32)) {
        let idxs = self.crossed(|o| o.crossed_by_rect(a, b));
        if idxs.is_empty() {
            return;
        }
        self.snapshot();
        for i in idxs {
            self.objects[i].erased.push(EraseStamp::Rect { a, b });
        }
        self.touch();
    }

    fn crossed(&self, pred: impl Fn(&AnnoObject) -> bool) -> Vec<usize> {
        (0..self.objects.len())
            .filter(|&i| pred(&self.objects[i]))
            .collect()
    }

    /// 撤销：弹最近一份快照恢复，当前份压入 redo，重渲染靠 revision 变触发。空栈 false。
    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(prev) => {
                self.redo.push(self.objects.clone());
                self.objects = prev;
                self.touch();
                true
            }
            None => false,
        }
    }

    /// 重做：弹 redo 恢复，当前份压回 undo。空栈 false。
    pub fn redo(&mut self) -> bool {
        match self.redo.pop() {
            Some(next) => {
                self.undo.push(self.objects.clone());
                self.objects = next;
                self.touch();
                true
            }
            None => false,
        }
    }

    /// 带类型过滤的命中（CHG-017 用户裁定"自己的工具才能拖自己的"）：
    /// 从顶往下找**第一个"allow 放行且压到"**的对象——不是"先找顶件再判类型"，
    /// 否则压在箭头上的铅笔线会挡住箭头，箭头工具就选不中自己那件了。
    /// 只看落墨几何不看 erased：被擦过一个洞的对象仍然选中（事实 18）。
    pub fn hit_matching(
        &self,
        pt: (f32, f32),
        tol: f32,
        allow: impl Fn(&Shape) -> bool,
    ) -> Option<usize> {
        (0..self.objects.len()).rev().find(|&i| {
            let obj = &self.objects[i];
            allow(&obj.shape) && obj.hit_dist(pt) <= tol
        })
    }

    /// 开始拖动一个既有对象：先压一份快照（一次拖动＝一条撤销）；随后 move_object 逐帧挪不再压。
    pub fn begin_move(&mut self) {
        self.snapshot();
    }

    /// 逐帧平移下标 idx 的对象（含其擦除痕迹一起走），bump revision。下标越界不动。
    pub fn move_object(&mut self, idx: usize, dx: f32, dy: f32) {
        if let Some(o) = self.objects.get_mut(idx) {
            o.translate(dx, dy);
            self.touch();
        }
    }

    /// 逐帧改形：把下标 idx 对象的第 cp 个控制点拖到 p（begin_move 已压过快照，这里只改不再压）。
    /// 改了形状才 bump revision；越界/无角点形状返回 false。
    pub fn resize_object(&mut self, idx: usize, cp: usize, p: (f32, f32)) -> bool {
        let changed = self
            .objects
            .get_mut(idx)
            .is_some_and(|o| o.drag_control(cp, p));
        if changed {
            self.touch();
        }
        changed
    }

    /// 删除选中对象：压一份快照后从列表移除，bump revision。下标越界 false。
    pub fn remove(&mut self, idx: usize) -> bool {
        if idx >= self.objects.len() {
            return false;
        }
        self.snapshot();
        self.objects.remove(idx);
        self.touch();
        true
    }

    /// 就地改一件文字的内容（二次编辑）：位置/字号/颜色都不动，只换字。
    /// 一次改＝一条撤销；下标越界或那件不是文字都返回 false、不压快照。
    pub fn set_text(&mut self, idx: usize, text: String) -> bool {
        let Some(obj) = self.objects.get(idx) else {
            return false;
        };
        if !matches!(obj.shape, Shape::Text { .. }) {
            return false;
        }
        self.snapshot();
        if let Shape::Text { text: t, .. } = &mut self.objects[idx].shape {
            *t = text;
        }
        self.touch();
        true
    }

    /// 改选中对象样式（一次改＝一条撤销）：只在**真的会改**时才压快照，避免空点击吃撤销条数。
    /// width 语义由 shape 自己认（文字＝字号、序号＝半径、其余线类＝线宽、马赛克不吃）。
    pub fn restyle(
        &mut self,
        idx: usize,
        width: f32,
        color: [u8; 4],
        style: Option<LineStyle>,
    ) -> bool {
        let Some(cur) = self.objects.get(idx) else {
            return false;
        };
        let mut trial = cur.clone();
        trial.set_style(width, color, style);
        if trial == *cur {
            return false;
        }
        self.snapshot();
        self.objects[idx].set_style(width, color, style);
        self.touch();
        true
    }
}

#[allow(dead_code)]
impl AnnoObject {
    /// 整体平移：几何点与自身擦除痕迹一起挪（擦除跟着对象走，事实 18）。
    pub fn translate(&mut self, dx: f32, dy: f32) {
        let shift = |p: &mut (f32, f32)| {
            p.0 += dx;
            p.1 += dy;
        };
        match &mut self.shape {
            Shape::Rect { a, b, .. } => {
                shift(a);
                shift(b);
            }
            Shape::Arrow { from, to, .. } => {
                shift(from);
                shift(to);
            }
            Shape::Line { a, b, .. } => {
                shift(a);
                shift(b);
            }
            Shape::Pencil { points, .. } => {
                for p in points.iter_mut() {
                    shift(p);
                }
            }
            Shape::Serial { center, .. } => shift(center),
            Shape::Text { at, .. } => shift(at),
            Shape::Mosaic { points, .. } => {
                for p in points.iter_mut() {
                    shift(p);
                }
            }
        }
        self.map_erased(|p| shift(p));
    }

    /// 点到该对象"落墨几何"的距离（落在墨上＝0）。橡皮笔刷半径 ≥ 此距离即算压到这一件。
    /// 只看几何不看 erased（与 REQ-004 命中同口径）。
    pub fn hit_dist(&self, p: (f32, f32)) -> f32 {
        match &self.shape {
            Shape::Rect { a, b, width, .. } => {
                let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
                let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
                let d = dist_to_segment(p, (x0, y0), (x1, y0))
                    .min(dist_to_segment(p, (x1, y0), (x1, y1)))
                    .min(dist_to_segment(p, (x1, y1), (x0, y1)))
                    .min(dist_to_segment(p, (x0, y1), (x0, y0)));
                (d - width / 2.0).max(0.0)
            }
            Shape::Line { a, b, width, .. } => (dist_to_segment(p, *a, *b) - width / 2.0).max(0.0),
            Shape::Arrow {
                from, to, width, ..
            } => {
                let [h1, h2] = arrow_head(*from, *to, *width);
                let d = dist_to_segment(p, *from, *to)
                    .min(dist_to_segment(p, *to, h1))
                    .min(dist_to_segment(p, *to, h2));
                (d - width / 2.0).max(0.0)
            }
            Shape::Pencil { points, width, .. } => {
                let mut d = f32::INFINITY;
                if points.len() == 1 {
                    d = dist_to_segment(p, points[0], points[0]);
                } else {
                    for w in points.windows(2) {
                        d = d.min(dist_to_segment(p, w[0], w[1]));
                    }
                }
                (d - width / 2.0).max(0.0)
            }
            Shape::Serial { center, radius, .. } => (dist(p, *center) - radius).max(0.0),
            Shape::Text {
                at,
                text,
                font_size,
                ..
            } => {
                let (_, w, h) = text_layout(text, *font_size);
                let (x0, y0, x1, y1) = (at.0, at.1, at.0 + w, at.1 + h);
                dist_to_rect(p, x0, y0, x1, y1)
            }
            Shape::Mosaic { points, width, .. } => {
                let mut d = f32::INFINITY;
                if points.len() == 1 {
                    d = dist_to_segment(p, points[0], points[0]);
                } else {
                    for pw in points.windows(2) {
                        d = d.min(dist_to_segment(p, pw[0], pw[1]));
                    }
                }
                (d - width / 2.0).max(0.0)
            }
        }
    }

    /// 对象**纯几何**包围盒（AABB，不含笔宽）。撤销重映射 `remap_erased` 靠新旧两份它算缩放，
    /// 所以这里刻意不掺样式尺寸：改一档粗细只该让线变粗，不该把擦除缺口一起吹大（REQ-005／事实 18）。
    /// 要"看得见的那一圈墨"用 [`AnnoObject::ink_box`]，两者不是一回事，别混用。
    pub fn bbox(&self) -> (f32, f32, f32, f32) {
        let pts = match &self.shape {
            Shape::Rect { a, b, .. } | Shape::Line { a, b, .. } => vec![*a, *b],
            Shape::Arrow { from, to, .. } => vec![*from, *to],
            Shape::Pencil { points, .. } | Shape::Mosaic { points, .. } => points.clone(),
            Shape::Serial { center, radius, .. } => {
                vec![
                    (center.0 - radius, center.1 - radius),
                    (center.0 + radius, center.1 + radius),
                ]
            }
            Shape::Text {
                at,
                text,
                font_size,
                ..
            } => {
                let (_, w, h) = text_layout(text, *font_size);
                vec![*at, (at.0 + w, at.1 + h)]
            }
        };
        let mut x0 = f32::INFINITY;
        let mut y0 = f32::INFINITY;
        let mut x1 = f32::NEG_INFINITY;
        let mut y1 = f32::NEG_INFINITY;
        for p in pts {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        (x0, y0, x1, y1)
    }

    /// **落墨**包围盒：几何点列外扩到这一件真正上墨的范围，选中框画它。
    /// 与 [`bbox`](AnnoObject::bbox) 分成两个函数是有意的——那个是纯几何（撤销重映射吃它），
    /// 这个必须含墨，否则**涂一条水平的马赛克，框是穿过带子正中的一根细线**（量过：笔迹压
    /// y=100、块度 24 时墨占 y 96..119，纯几何盒只有 y 100..100），用户看着像"点了没选中"。
    /// 每一档外扩都取自落墨那侧的同一支算法，别在这里另发明数字：线状件是 [`paint_segment`] 的
    /// 圆头半径（半笔宽）；箭头是把两条头斜线的真实落点 [`arrow_head`] 和两端点一起取 AABB 再加半笔宽
    /// ——三段都是圆头线段，上墨极值只可能在端点外半笔宽处。曾按"几何盒四周外扩半根头长"省事，
    /// 那版只够住翼尖的**垂直**分量：杆一短，斜向的翼尖就从起笔那头探出盒子（量过：
    /// 粗细 7·杆长 10·45° 有 **84 个有墨像素在盒外**；改完同档 0 个，长箭头尖端前方也不再白留
    /// 半根头长的空档）。
    /// 马赛克走 [`mosaic_grid_box`]——方块对齐整幅网格且**整块**上墨，盒子直接停在最外一圈被涂到的
    /// 格边界上（量过：粗细 4·块度 24 横涂一条，盒 x 24..216 · y 96..120 对上实测墨
    /// x 24..215 · y 96..119，四边差不到 1 像素，而不是按"半宽＋一整格"上下各松出一格多）。
    /// 沿笔迹那一端个别档会多带一格（圆头够不到角上的方块，AABB 推不出这个角），
    /// 见 `mosaic_ink_box_hugs_the_band_it_paints`；序号盒已含半径（数字压在圆盘里）、
    /// 文字盒已按行高算过（见 `text_hit_box_covers_every_inked_row`）。
    pub fn ink_box(&self) -> (f32, f32, f32, f32) {
        let (x0, y0, x1, y1) = self.bbox();
        let grow = |pad: f32| (x0 - pad, y0 - pad, x1 + pad, y1 + pad);
        match &self.shape {
            Shape::Rect { width, .. } | Shape::Line { width, .. } | Shape::Pencil { width, .. } => {
                grow(*width / 2.0)
            }
            Shape::Arrow {
                from, to, width, ..
            } => {
                let cap = width / 2.0;
                let [w1, w2] = arrow_head(*from, *to, *width);
                (
                    x0.min(w1.0).min(w2.0) - cap,
                    y0.min(w1.1).min(w2.1) - cap,
                    x1.max(w1.0).max(w2.0) + cap,
                    y1.max(w1.1).max(w2.1) + cap,
                )
            }
            Shape::Mosaic { width, block, .. } => {
                let (gx0, gy0, gx1, gy1) = mosaic_grid_box((x0, y0, x1, y1), *width, *block);
                (x0.min(gx0), y0.min(gy0), x1.max(gx1), y1.max(gy1))
            }
            Shape::Serial { .. } | Shape::Text { .. } => grow(0.0),
        }
    }

    /// 画笔橡皮这段轨迹是否压到本对象：任一轨迹点离落墨几何 ≤ 半笔宽。
    pub fn crossed_by_pen(&self, points: &[(f32, f32)], width: f32) -> bool {
        let r = width / 2.0;
        points.iter().any(|&p| self.hit_dist(p) <= r)
    }

    /// 矩形橡皮区是否压到本对象：AABB 相交。比的是**落墨盒**——矩形框在带子上却没碰到
    /// 中线，用户看到的那一格马赛克就该被擦到（几何盒只到中心线，会漏掉整条带的外半截）。
    pub fn crossed_by_rect(&self, a: (f32, f32), b: (f32, f32)) -> bool {
        let (ox0, oy0, ox1, oy1) = self.ink_box();
        let (rx0, rx1) = (a.0.min(b.0), a.0.max(b.0));
        let (ry0, ry1) = (a.1.min(b.1), a.1.max(b.1));
        rx0 <= ox1 && rx1 >= ox0 && ry0 <= oy1 && ry1 >= oy0
    }

    /// 改形用的控制点：矩形框 4 角（左上→右上→右下→左下），直线/箭头 2 端点。
    /// 铅笔/马赛克/序号/文字返回空——它们只整体移动，不拖角改形。
    pub fn control_points(&self) -> Vec<(f32, f32)> {
        match &self.shape {
            Shape::Rect { a, b, .. } => {
                let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
                let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
                vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            }
            Shape::Line { a, b, .. } => vec![*a, *b],
            Shape::Arrow { from, to, .. } => vec![*from, *to],
            Shape::Pencil { .. }
            | Shape::Serial { .. }
            | Shape::Text { .. }
            | Shape::Mosaic { .. } => vec![],
        }
    }

    /// 把第 idx 个控制点拖到 p 改对象几何，返回是否真的改了形状（调用方据此决定压不压撤销快照）。
    /// 对角拖过后两值可能交叉，但 render/hit/bbox 都按 min/max 归一，无需当场纠正。
    /// 改形成功时擦除痕迹按同一变换一起走（见 `remap_erased`）。
    pub fn drag_control(&mut self, idx: usize, p: (f32, f32)) -> bool {
        let was = self.bbox();
        let changed = match &mut self.shape {
            Shape::Rect { a, b, .. } => {
                let (mut x0, mut x1) = (a.0.min(b.0), a.0.max(b.0));
                let (mut y0, mut y1) = (a.1.min(b.1), a.1.max(b.1));
                match idx {
                    0 => {
                        x0 = p.0;
                        y0 = p.1;
                    }
                    1 => {
                        x1 = p.0;
                        y0 = p.1;
                    }
                    2 => {
                        x1 = p.0;
                        y1 = p.1;
                    }
                    3 => {
                        x0 = p.0;
                        y1 = p.1;
                    }
                    _ => return false,
                }
                *a = (x0, y0);
                *b = (x1, y1);
                true
            }
            Shape::Line { a, b, .. } => {
                match idx {
                    0 => *a = p,
                    1 => *b = p,
                    _ => return false,
                }
                true
            }
            Shape::Arrow { from, to, .. } => {
                match idx {
                    0 => *from = p,
                    1 => *to = p,
                    _ => return false,
                }
                true
            }
            _ => false,
        };
        if changed {
            self.remap_erased(was);
        }
        changed
    }

    /// 逐点搬本件的擦除痕迹（平移与缩放共用这一条走法）。
    fn map_erased(&mut self, mut map: impl FnMut(&mut (f32, f32))) {
        for s in &mut self.erased {
            match s {
                EraseStamp::Pen { points, .. } => points.iter_mut().for_each(&mut map),
                EraseStamp::Rect { a, b } => {
                    map(a);
                    map(b);
                }
            }
        }
    }

    /// 改形后把擦除痕迹按**旧包围盒 → 新包围盒**那份缩放平移一起变换（REQ-005：
    /// 缺口跟着几何走，不留在原地）。某一轴旧包围盒是零宽/零高（水平线、垂直线、
    /// 拖成一个点）时那一轴保持原值不动——除零没有定义，宁可不动也不许出 NaN。
    /// 擦除笔刷的**粗细**不参与缩放：那是橡皮运行态的笔刷尺寸，不是对象几何。
    fn remap_erased(&mut self, was: (f32, f32, f32, f32)) {
        let (wx0, wy0, wx1, wy1) = was;
        let (x0, y0, x1, y1) = self.bbox();
        let same = |a: f32, b: f32| (a - b).abs() < 0.001;
        if same(x0, wx0) && same(y0, wy0) && same(x1, wx1) && same(y1, wy1) {
            return;
        }
        let stretch = |new0: f32, new1: f32, old0: f32, old1: f32| -> f32 {
            let span = old1 - old0;
            if span.abs() < 0.001 {
                1.0
            } else {
                (new1 - new0) / span
            }
        };
        let sx = stretch(x0, x1, wx0, wx1);
        let sy = stretch(y0, y1, wy0, wy1);
        self.map_erased(|p| {
            p.0 = x0 + (p.0 - wx0) * sx;
            p.1 = y0 + (p.1 - wy0) * sy;
        });
    }

    /// 换样式：改线宽/颜色/线样式（文字那格 width 槽当字号）。序号无宽度、马赛克无样式，
    /// 按各自字段处理。`style` 传 `None` = 这一趟不动样式（CHG-017：三项控件分开点，
    /// 各点各的一条撤销，不许点一次粗细把样式也顺手改了）。
    /// 序号换半径档、文字换字号档＝这一件被缩放，擦除痕迹跟着一起走（同 `drag_control`）。
    pub fn set_style(&mut self, width: f32, color: [u8; 4], style: Option<LineStyle>) {
        let was = self.bbox();
        let set_line = |w: &mut f32, c: &mut [u8; 4], s: &mut LineStyle| {
            *w = width;
            *c = color;
            if let Some(st) = style {
                *s = st;
            }
        };
        match &mut self.shape {
            Shape::Rect {
                width: w,
                color: c,
                style: s,
                ..
            }
            | Shape::Arrow {
                width: w,
                color: c,
                style: s,
                ..
            }
            | Shape::Line {
                width: w,
                color: c,
                style: s,
                ..
            }
            | Shape::Pencil {
                width: w,
                color: c,
                style: s,
                ..
            } => set_line(w, c, s),
            // 序号标：半径跟着大小档走（用户 2026-11-23 拍板"顺手修"）。上一版这里只改颜色，
            // 于是选中一个序号去动"大小"那颗下拉＝点了没反应——第二颗里的控件成了摆设。
            Shape::Serial {
                radius, color: c, ..
            } => {
                *radius = width;
                *c = color;
            }
            Shape::Text {
                font_size,
                color: c,
                ..
            } => {
                *font_size = width;
                *c = color;
            }
            Shape::Mosaic { .. } => {}
        }
        self.remap_erased(was);
    }
}

/// 两点欧氏距离。
#[allow(dead_code)]
fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 点到矩形（x0,y0)-(x1,y1) 的距离：在内为 0，否则到最近边/角。
#[allow(dead_code)]
fn dist_to_rect(p: (f32, f32), x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let dx = (x0 - p.0).max(p.0 - x1).max(0.0);
    let dy = (y0 - p.1).max(p.1 - y1).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

/// 逐字推进比缓存（字符 → 占多少个 em）。选中框和命中判定在每次鼠标移动里逐件问一遍，
/// 所以量宽不许每次都去解析一面字体（量过：`FileMetrics::open` 一次约 69 微秒，命中缓存查一次
/// 约 0.13 微秒）。这里存**比例**而不是像素——推进宽度线性于字号
/// （字号 20 与 36 逐字量过，比值一字不差），三档字号共用一张表，用户换字号也不会让它失效。
static TEXT_EM: OnceLock<Mutex<HashMap<char, f32>>> = OnceLock::new();
/// 这台机器打不开本机字体（跨平台退路）：登记一次，此后不再为每个新字重试一遍。
static TEXT_EM_NO_FONT: AtomicBool = AtomicBool::new(false);

fn text_em_cache() -> &'static Mutex<HashMap<char, f32>> {
    TEXT_EM.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 文字宽度（**em 倍数**，调用方乘字号换成像素）——只给命中与选中框用。
/// 量的就是落墨那支字体的逐字推进：[`FileMetrics::text_width`] 与绘制挪笔同一条 `advance`
/// （`ice_vision::paint` 模块注释第 4 条），所以框住的多宽就是画出来的多宽；两支本机字体
/// 都画不出的字是 0 em（不占位），与落墨侧"跳过那个字符、不占推进宽度"同口径。
///
/// 老写法是全码位估算（全角 1.0、其余一律 0.6），两个方向都露馅：`MMMMWWWW` 字号 20 真实占
/// 7.52 em、估算只有 4.8 em，**53 个像素的墨落在盒外**——点那半截字＝当成空白新建一件，
/// 选中框把字切掉一截，矩形橡皮也擦不到；反方向 `iiiiil` 真实 1.2 em、估算 3.6 em，
/// 选中框比字本身肥 50 像素。那条 0.6 如今只剩字体打不开时的退路（[`estimate_advance_em`]）。
pub fn text_advance(text: &str) -> f32 {
    let mut cache = text_em_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut font: Option<FileMetrics> = None;
    let mut font_tried = TEXT_EM_NO_FONT.load(Ordering::Relaxed);
    let mut total = 0.0f32;
    for c in text.chars() {
        let em = match cache.get(&c) {
            Some(&em) => em,
            None => {
                if !font_tried {
                    font = match FileMetrics::open() {
                        Ok(metrics) => Some(metrics),
                        Err(_) => {
                            TEXT_EM_NO_FONT.store(true, Ordering::Relaxed);
                            None
                        }
                    };
                    font_tried = true;
                }
                let measured = match &font {
                    Some(metrics) => metrics.text_width(c.encode_utf8(&mut [0u8; 4]), 1.0),
                    None => estimate_advance_em(c),
                };
                cache.insert(c, measured);
                measured
            }
        };
        total += em;
    }
    total
}

/// 码位估算：全角（中日韩汉字、假名、韩文、CJK 与全角标点）占 1.0 em，其余 0.6 em。
/// 只在 [`text_advance`] 打不开本机字体时用。用户 2026-11-19 拍到"选中框比文本本身小太多"，
/// 根因就是中文也按拉丁的 0.6 量。
fn estimate_advance_em(c: char) -> f32 {
    if is_wide(c) { 1.0 } else { 0.6 }
}

/// 标注文字按行拆开（CHG-018 REQ-003）。用 `split('\n')` 而**不是** `lines()`：
/// 后者会吞掉尾部空行，而"写一行、空一行、再写一行"里那个空行是要占位的——
/// 用户按下的回车不能凭空消失。
pub fn text_lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

/// 多行文字的**几何——全仓唯一一处定义**：返回 (各行, 宽, 高)。命中与包围盒读它；
/// 宽 = 最宽那一行（按 [`text_advance`] 的真实逐字推进累加），高 = **行数 × 行高**（CHG-018
/// REQ-004 原话，落墨每行推进的也是行高）。行高取 `LINE_HEIGHT_RATIO`——那是
/// [`Metrics::line_height`] 的默认算法，`paint_shape` 逐行推进用的就是它，两处必须同源。
/// 横向与落墨同源（同一条 `advance`），纵向仍留有余量：栅格按行盒外扩了 `INK_PAD_RATIO`，
/// 但**行高不许换成字号**——字号比行高小 20%，行数一多，
/// 最后一行底下那一截有墨却落在盒外，用户点它＝当成空白新建一件。
pub fn text_layout(text: &str, font_size: f32) -> (Vec<&str>, f32, f32) {
    let lines = text_lines(text);
    let widest = lines
        .iter()
        .map(|line| text_advance(line))
        .fold(0.0f32, f32::max);
    let w = (widest * font_size).max(1.0);
    let h = lines.len() as f32 * font_size * LINE_HEIGHT_RATIO;
    (lines, w, h)
}

/// 全角（占一个 em）的码位段：中日韩汉字、假名、韩文、CJK 标点与全角形式。
fn is_wide(c: char) -> bool {
    matches!(
        u32::from(c),
        0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
    )
}

/// 渲染整层，但**跳过 `hide` 那一件**（CHG-016 消重影：再编辑一件已存在的文字时，
/// 输入框里已经显示着它的内容，渲染层再画一遍就叠成重影）。
/// `None` 或下标越界时与 [`render`] 完全等价——不许出现第二套渲染算法。
pub fn render_excluding(
    objects: &[AnnoObject],
    hide: Option<usize>,
    background: &RgbaImage,
    metrics: &FileMetrics,
) -> RgbaImage {
    let Some(hide) = hide.filter(|i| *i < objects.len()) else {
        return render(objects, background, metrics);
    };
    let visible: Vec<AnnoObject> = objects
        .iter()
        .enumerate()
        .filter(|(k, _)| *k != hide)
        .map(|(_, o)| o.clone())
        .collect();
    render(&visible, background, metrics)
}

#[allow(dead_code)]
/// 按列表序逐件重渲染整层：每件先画几何进临时 tile、再用该件 erased 对 tile 自身
/// destination-out 减 alpha，最后合成进层。叠放序＝列表序＝落笔序（H1 与旧像素引擎逐像素同源）。
pub fn render(objects: &[AnnoObject], background: &RgbaImage, metrics: &FileMetrics) -> RgbaImage {
    let (w, h) = (background.width(), background.height());
    let mut layer = RgbaImage::new(w, h);
    let mut tile = RgbaImage::new(w, h);
    for obj in objects {
        for p in tile.pixels_mut() {
            *p = image::Rgba([0, 0, 0, 0]);
        }
        paint_shape(&mut tile, &obj.shape, background, metrics);
        for stamp in &obj.erased {
            punch_stamp(&mut tile, stamp);
        }
        composite_into(&mut layer, &tile, 0, 0);
    }
    layer
}

/// 单件对象的几何落像素（纯绘制，无 undo 副作用），复用既有光栅基元。
#[allow(dead_code)]
fn paint_shape(img: &mut RgbaImage, shape: &Shape, background: &RgbaImage, metrics: &FileMetrics) {
    match shape {
        Shape::Rect {
            a,
            b,
            width,
            color,
            style,
        } => {
            let half = width / 2.0;
            let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
            let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
            for (p, q) in [
                ((x0, y0), (x1, y0)),
                ((x1, y0), (x1, y1)),
                ((x1, y1), (x0, y1)),
                ((x0, y1), (x0, y0)),
            ] {
                for (s, e) in dash_segments(p, q, *style, *width) {
                    paint_segment(img, s, e, half, *color);
                }
            }
        }
        Shape::Line {
            a,
            b,
            width,
            color,
            style,
        } => {
            for (s, e) in dash_segments(*a, *b, *style, *width) {
                paint_segment(img, s, e, width / 2.0, *color);
            }
        }
        Shape::Arrow {
            from,
            to,
            width,
            color,
            style,
        } => {
            let half = width / 2.0;
            let [h1, h2] = arrow_head(*from, *to, *width);
            // 杆按样式切段；**头保持实线**——头只有几像素长，虚线化会碎成一两个点，
            // 方向就读不出来了（用户要的是"样式"，不是把箭头变成断点）。
            for (s, e) in dash_segments(*from, *to, *style, *width) {
                paint_segment(img, s, e, half, *color);
            }
            paint_segment(img, *to, h1, half, *color);
            paint_segment(img, *to, h2, half, *color);
        }
        Shape::Pencil {
            points,
            width,
            color,
            style,
        } => {
            let half = width / 2.0;
            for pair in points.windows(2) {
                for (s, e) in dash_segments(pair[0], pair[1], *style, *width) {
                    paint_segment(img, s, e, half, *color);
                }
            }
            if let Some(&p) = points.first() {
                if points.len() == 1 {
                    paint_segment(img, p, p, half, *color);
                }
            }
        }
        Shape::Serial {
            center,
            radius,
            number,
            color,
        } => {
            let font_size = radius * 1.2;
            let line_h = metrics.line_height(font_size);
            let area = PixelRect::new(
                center.0 - radius,
                center.1 - line_h / 2.0,
                radius * 2.0,
                line_h,
            );
            let label = number.to_string();
            paint_segment(img, *center, *center, *radius, *color);
            stamp_line(
                img,
                area,
                &label,
                font_size,
                Align::Center,
                [255, 255, 255, 255],
                metrics,
            );
        }
        Shape::Text {
            at,
            text,
            font_size,
            color,
        } => {
            let t = text.trim();
            if t.is_empty() {
                return;
            }
            let line_h = metrics.line_height(*font_size);
            // 逐行落：单行时 lines 只有一项，走的还是原来那一次调用、同一个 area 算法
            // ——REQ-003 那条"实/单行必须与现状逐像素相同"就靠这个不変（停止条件 1）。
            // 空行只推进 y 不落墨：回车占位，但没字就不该有墨。
            for (i, line) in text_lines(t).iter().enumerate() {
                let y = at.1 + i as f32 * line_h;
                if line.trim().is_empty() {
                    continue;
                }
                let width = metrics.text_width(line, *font_size);
                let area = PixelRect::new(at.0, y, width.max(1.0), line_h);
                stamp_line(img, area, line, *font_size, Align::Left, *color, metrics);
            }
        }
        Shape::Mosaic {
            points,
            width,
            block,
        } => mosaic_brush_paint(img, background, points, *width, *block),
    }
}

/// 对 tile 自身按擦除痕迹 destination-out 减 alpha（复用 CHG-014 erase 那套覆盖率算法）。
#[allow(dead_code)]
fn punch_stamp(img: &mut RgbaImage, stamp: &EraseStamp) {
    match stamp {
        EraseStamp::Pen { points, width } => {
            let r = width / 2.0;
            let segs: Vec<((f32, f32), (f32, f32))> = if points.len() < 2 {
                points.iter().map(|&p| (p, p)).collect()
            } else {
                points.windows(2).map(|w| (w[0], w[1])).collect()
            };
            for (a, b) in segs {
                for_each_covered_pixel(img, a, b, r, |img, x, y, cov| {
                    let px = img.get_pixel_mut(x as u32, y as u32);
                    px[3] = ((px[3] as f32) * (1.0 - cov)).round() as u8;
                });
            }
        }
        EraseStamp::Rect { a, b } => {
            let (w, h) = (img.width(), img.height());
            let x0 = (a.0.min(b.0).floor().max(0.0) as u32).min(w);
            let x1 = (a.0.max(b.0).ceil().max(0.0) as u32).min(w);
            let y0 = (a.1.min(b.1).floor().max(0.0) as u32).min(h);
            let y1 = (a.1.max(b.1).ceil().max(0.0) as u32).min(h);
            for y in y0..y1 {
                for x in x0..x1 {
                    img.get_pixel_mut(x, y)[3] = 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [220, 40, 40, 255];

    fn alpha(l: &Layer, x: u32, y: u32) -> u8 {
        l.image.get_pixel(x, y)[3]
    }

    #[test]
    fn rect_paints_four_edges_and_leaves_interior_transparent() {
        let mut l = Layer::new(64, 64);
        l.rect_stroke((10.0, 10.0), (50.0, 40.0), 3.0, RED);
        for (x, y) in [(30, 10), (30, 40), (10, 25), (50, 25)] {
            assert!(alpha(&l, x, y) > 200, "边中点 ({x},{y}) 应不透明");
        }
        assert_eq!(alpha(&l, 30, 25), 0, "框内部必须透明");
        assert_eq!(alpha(&l, 5, 5), 0, "框外必须透明");
        assert_eq!(l.revision, 1);
    }

    #[test]
    fn erase_half_a_line_leaves_the_other_half() {
        let mut l = Layer::new(64, 64);
        l.line((10.0, 32.0), (54.0, 32.0), 4.0, RED);
        l.erase((10.0, 32.0), (30.0, 32.0), 6.0);
        assert_eq!(alpha(&l, 20, 32), 0, "擦过的那半必须全透明");
        assert!(alpha(&l, 45, 32) > 200, "没擦到的那半必须还在");
        assert_eq!(l.revision, 2);
    }

    #[test]
    fn composite_leaves_background_untouched_where_layer_is_transparent() {
        let mut base = RgbaImage::from_pixel(64, 64, image::Rgba([30, 60, 120, 255]));
        let mut l = Layer::new(64, 64);
        l.rect_stroke((10.0, 10.0), (50.0, 40.0), 3.0, RED);
        composite_into(&mut base, &l.image, 0, 0);
        assert_eq!(
            *base.get_pixel(30, 25),
            image::Rgba([30, 60, 120, 255]),
            "层透明处背景必须逐像素不变"
        );
        assert_ne!(*base.get_pixel(30, 10), image::Rgba([30, 60, 120, 255]));
    }

    #[test]
    fn composite_offset_only_touches_the_crop_region() {
        let mut base = RgbaImage::from_pixel(16, 16, image::Rgba([9, 9, 9, 255]));
        let mut l = Layer::new(64, 64);
        l.line((20.0, 20.0), (40.0, 20.0), 4.0, RED);
        composite_into(&mut base, &l.image, 16, 16);
        assert!(base.get_pixel(8, 4)[0] > 100, "裁区内 (20-16,20-16) 应带红");
        assert_eq!(*base.get_pixel(0, 0), image::Rgba([9, 9, 9, 255]));
    }

    #[test]
    fn arrow_head_is_symmetric_and_shaft_reaches_the_tip() {
        let from = (10.0, 10.0);
        let to = (50.0, 50.0);
        let [h1, h2] = arrow_head(from, to, 3.0);
        let d1 = ((h1.0 - to.0).powi(2) + (h1.1 - to.1).powi(2)).sqrt();
        let d2 = ((h2.0 - to.0).powi(2) + (h2.1 - to.1).powi(2)).sqrt();
        assert!((d1 - d2).abs() < 1e-3, "两条头斜线必须等长");
        assert!(d1 > 10.0, "头长要有下限");
        let mut l = Layer::new(64, 64);
        l.arrow(from, to, 3.0, RED);
        assert!(alpha(&l, 48, 48) > 200, "尖端附近必须有墨");
        assert!(alpha(&l, 30, 30) > 200, "杆中点必须有墨");
    }

    #[test]
    fn pencil_paints_every_vertex_of_the_polyline() {
        let mut l = Layer::new(64, 64);
        l.pencil(&[(5.0, 5.0), (20.0, 30.0), (40.0, 10.0)], 3.0, RED);
        for (x, y) in [(5, 5), (20, 30), (40, 10)] {
            assert!(alpha(&l, x, y) > 200, "折线顶点 ({x},{y}) 应有墨");
        }
    }

    #[test]
    fn erase_on_empty_layer_changes_nothing_visible() {
        let mut l = Layer::new(32, 32);
        l.erase((0.0, 0.0), (31.0, 31.0), 8.0);
        assert!(l.image.pixels().all(|p| p[3] == 0));
    }

    /// 序号标：圆内是色底、中心有白字墨迹、圆外全透明。字体读不出的机器上
    /// 这一条自动跳过（与 ice-vision 的字体用例同一个门槛）。
    #[test]
    fn number_badge_paints_a_disk_with_a_white_digit() {
        let Ok(m) = FileMetrics::open() else { return };
        let mut l = Layer::new(64, 64);
        l.number_badge((32.0, 32.0), 14.0, 1, RED, &m);
        let rim = l.image.get_pixel(32, 20);
        assert!(
            rim[3] > 200 && rim[0] > 150 && rim[1] < 100,
            "圆内上缘应是红底，读到的 {rim:?}"
        );
        let white_ink = l
            .image
            .enumerate_pixels()
            .filter(|(x, y, _)| (24..40).contains(x) && (24..40).contains(y))
            .filter(|(_, _, p)| p[3] > 200 && p[0] > 200 && p[1] > 200 && p[2] > 200)
            .count();
        assert!(white_ink > 0, "圆心一带必须有白数字的墨迹");
        assert_eq!(alpha(&l, 32, 5), 0, "圆外必须透明");
        assert_eq!(l.revision, 1);
    }

    #[test]
    fn text_stamps_ink_and_blank_text_touches_nothing() {
        let Ok(m) = FileMetrics::open() else { return };
        let mut l = Layer::new(200, 64);
        assert_eq!(l.text((10.0, 10.0), "   ", 20.0, RED, &m), 0);
        assert_eq!(l.revision, 0, "空白输入不许 touch");
        let missing = l.text((10.0, 10.0), "标注", 20.0, RED, &m);
        assert_eq!(missing, 0, "黑体画得出这两个字");
        assert_eq!(l.revision, 1);
        assert!(
            l.image.pixels().any(|p| p[3] > 200 && p[0] > 150),
            "得有红墨落下去"
        );
    }

    /// 马赛克：块内一色（盒式平均）、不透明、区外一个像素不动。
    #[test]
    fn mosaic_averages_blocks_and_stays_opaque() {
        let mut bg = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let v = if x < 32 { 0 } else { 255 };
                bg.put_pixel(x, y, image::Rgba([v, v, v, 255]));
            }
        }
        let mut l = Layer::new(64, 64);
        l.mosaic(&bg, (16.0, 16.0), (48.0, 48.0), 8);
        assert_eq!(*l.image.get_pixel(20, 20), image::Rgba([0, 0, 0, 255]));
        assert_eq!(
            *l.image.get_pixel(36, 20),
            image::Rgba([255, 255, 255, 255])
        );
        assert_eq!(alpha(&l, 8, 8), 0, "区外必须透明");
        assert_eq!(l.revision, 1);
        // 块格横跨黑白交界时，块内是平均灰而不是条纹
        let mut l2 = Layer::new(64, 64);
        l2.mosaic(&bg, (24.0, 24.0), (40.0, 40.0), 16);
        let p = l2.image.get_pixel(28, 28);
        assert!(
            p[0] > 60 && p[0] < 200,
            "跨交界的块应是平均灰，读到的 {p:?}"
        );
    }

    #[test]
    fn mosaic_on_a_zero_width_rect_touches_nothing() {
        let bg = RgbaImage::from_pixel(32, 32, image::Rgba([10, 10, 10, 255]));
        let mut l = Layer::new(32, 32);
        l.mosaic(&bg, (8.0, 8.0), (8.0, 20.0), 4);
        assert_eq!(l.revision, 0);
        assert!(l.image.pixels().all(|p| p[3] == 0));
    }

    /// REQ-003：换粗细档，落层线宽跟着变（同一条线，粗档不透明像素更多）。
    #[test]
    fn thicker_tier_paints_a_wider_line() {
        let count = |w: f32| {
            let mut l = Layer::new(64, 64);
            l.line((8.0, 32.0), (56.0, 32.0), w, PALETTE[0]);
            l.image.pixels().filter(|p| p[3] > 0).count()
        };
        assert!(
            count(THICKNESS[2]) > count(THICKNESS[1]) && count(THICKNESS[1]) > count(THICKNESS[0]),
            "细<中<粗三档落层宽度必须递增"
        );
    }

    /// REQ-003：换色板，落层颜色跟着变；默认档（0）就是红。
    #[test]
    fn palette_tier_changes_the_painted_color_and_default_is_red() {
        assert_eq!(PALETTE[0], [220, 40, 40, 255], "默认红在最前");
        let mid = |c: [u8; 4]| {
            let mut l = Layer::new(64, 64);
            l.line((8.0, 32.0), (56.0, 32.0), THICKNESS[1], c);
            *l.image.get_pixel(32, 32)
        };
        let red = mid(PALETTE[0]);
        let blue = mid(PALETTE[2]);
        assert_eq!(red.0, [220, 40, 40, 255]);
        assert_eq!(blue.0, [40, 110, 220, 255]);
        assert_ne!(red, blue);
    }

    /// REQ-004（CHG-017 改判）：呈现从档名换成**数字与色块**后，档名常量没人读了、随这一笔删掉。
    /// 删它们不许动档位本身——数量与取值仍是一格没改：3 档粗细、6 档颜色，默认中档与红。
    #[test]
    fn tier_counts_and_defaults_are_unchanged() {
        assert_eq!(THICKNESS.len(), 3, "粗细仍是三档");
        assert_eq!(
            THICKNESS[1], 4.0,
            "默认中档＝4 点：样式药丸里显示的数字就是它"
        );
        assert_eq!(PALETTE.len(), 6, "颜色仍是六块");
        assert_eq!(PALETTE[0], [220, 40, 40, 255], "默认红在最前");
    }

    /// REQ-001：撤销把整层恢复到落笔前**逐像素一致**（含 alpha=0 的还原），
    /// revision 加一让显示侧重传纹理；再撤一次空栈返回 false、层一个像素不动。
    #[test]
    fn undo_restores_the_layer_pixel_exact() {
        let mut l = Layer::new(64, 64);
        let before = l.image.clone();
        l.line((10.0, 32.0), (54.0, 32.0), 4.0, RED);
        assert_ne!(l.image, before);
        let rev = l.revision;
        assert!(l.undo());
        assert_eq!(l.image, before, "撤销必须逐像素回到落笔前");
        assert_eq!(l.revision, rev + 1);
        let after_undo = l.image.clone();
        assert!(!l.undo(), "空栈撤销返回 false");
        assert_eq!(l.image, after_undo);
        assert_eq!(l.revision, rev + 1, "空栈撤销不许动 revision");
    }

    /// REQ-001：铅笔一次拖拽各段累积前像，松手整段算**一条**——一次撤销全段消失。
    #[test]
    fn one_drag_is_one_undo_entry() {
        let mut l = Layer::new(64, 64);
        let before = l.image.clone();
        l.begin_stroke();
        l.pencil(&[(5.0, 5.0), (20.0, 30.0)], 3.0, RED);
        l.pencil(&[(20.0, 30.0), (40.0, 10.0)], 3.0, RED);
        l.pencil(&[(40.0, 10.0), (55.0, 45.0)], 3.0, RED);
        l.end_stroke();
        assert!(l.undo(), "三段拖拽只入一条，一次就该撤掉");
        assert_eq!(l.image, before, "整段拖拽一次撤销全回到空白");
        assert!(!l.undo(), "不许剩第二条");
    }

    /// REQ-001：橡皮擦掉的 alpha 也能撤回来（前像抄的是擦之前的墨）。
    #[test]
    fn undo_restores_erased_ink() {
        let mut l = Layer::new(64, 64);
        l.line((10.0, 32.0), (54.0, 32.0), 4.0, RED);
        let after_line = l.image.clone();
        l.erase((10.0, 32.0), (30.0, 32.0), 6.0);
        assert_eq!(alpha(&l, 20, 32), 0);
        assert!(l.undo());
        assert_eq!(l.image, after_line, "撤销把擦掉的那半墨原样还回来");
        assert!(alpha(&l, 20, 32) > 200);
    }

    /// REQ-001 / Q-003：条数封 30——第 31 笔入栈时最旧那条被丢，只能撤 30 次。
    #[test]
    fn entry_cap_keeps_only_thirty() {
        let mut l = Layer::new(64, 64);
        for i in 0..31 {
            let y = 2.0 + i as f32 * 2.0;
            l.line((2.0, y), (60.0, y), 1.0, RED);
        }
        let mut n = 0;
        while l.undo() {
            n += 1;
            assert!(n <= MAX_UNDO_ENTRIES, "撤销次数不许超过条数上限");
        }
        assert_eq!(n, MAX_UNDO_ENTRIES);
        assert!(alpha(&l, 30, 2) > 0, "最旧那笔已被丢出栈，撤不掉、墨还在");
    }

    /// REQ-001 / Q-003：字节封 64MB——整层大快照入栈超限时从栈首丢最旧。
    /// 2048² 一层 16MB，五条整层前像 80MB > 64MB，入第五条时丢最旧，栈里剩四条。
    #[test]
    fn byte_cap_drops_the_oldest_snapshots() {
        let mut l = Layer::new(2048, 2048);
        for _ in 0..5 {
            l.rect_stroke((0.0, 0.0), (2047.0, 2047.0), 2.0, RED);
        }
        let mut n = 0;
        while l.undo() {
            n += 1;
        }
        assert_eq!(n, 4, "64MB 装得下四条 16MB，第五条挤掉最旧");
    }

    /// REQ-001：空拖拽（按下没画就松手）不入栈、不动 revision。
    #[test]
    fn an_empty_drag_pushes_nothing() {
        let mut l = Layer::new(32, 32);
        l.begin_stroke();
        l.end_stroke();
        assert_eq!(l.revision, 0);
        assert!(!l.undo());
    }

    // ── 对象引擎（CHG-016 T-001）────────────────────────────────

    /// REQ-001：空对象列表渲染得全透明层，尺寸＝背景尺寸（物理像素）。
    #[test]
    fn render_empty_list_is_fully_transparent() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::from_pixel(32, 32, image::Rgba([10, 20, 30, 255]));
        let layer = render(&[], &bg, &m);
        assert_eq!(layer.width(), 32);
        assert_eq!(layer.height(), 32);
        assert!(layer.pixels().all(|p| p[3] == 0), "空列表必须全透明");
    }

    /// H1：单件 Rect 的对象渲染与旧像素引擎 rect_stroke 逐像素一致。
    #[test]
    fn render_rect_matches_pixel_engine() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let obj = AnnoObject {
            shape: Shape::Rect {
                a: (10.0, 10.0),
                b: (50.0, 40.0),
                width: 3.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        let rendered = render(&[obj], &bg, &m);
        let mut l = Layer::new(64, 64);
        l.rect_stroke((10.0, 10.0), (50.0, 40.0), 3.0, RED);
        assert_eq!(
            rendered, l.image,
            "对象渲染必须与旧像素引擎逐像素一致（H1）"
        );
    }

    /// 事实 18：擦除是对象自身的透明痕迹——擦半条线只擦那半条，且 translate 后缺口跟着挪。
    #[test]
    fn erased_punch_is_partial_and_follows_translate() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let mut obj = AnnoObject {
            shape: Shape::Line {
                a: (10.0, 32.0),
                b: (54.0, 32.0),
                width: 4.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![EraseStamp::Pen {
                points: vec![(10.0, 32.0), (30.0, 32.0)],
                width: 12.0,
            }],
        };
        let layer = render(&[obj.clone()], &bg, &m);
        assert_eq!(layer.get_pixel(20, 32)[3], 0, "擦过的那半必须透明");
        assert!(layer.get_pixel(45, 32)[3] > 200, "没擦的那半必须还在");

        obj.translate(0.0, 10.0);
        let moved = render(&[obj], &bg, &m);
        assert_eq!(moved.get_pixel(20, 42)[3], 0, "擦除跟着对象挪到 y=42");
        assert!(moved.get_pixel(45, 42)[3] > 200, "没擦那半也挪到 y=42");
        assert_eq!(moved.get_pixel(20, 32)[3], 0, "原 y=32 整条已挪走、透明");
    }

    /// REQ-001：ObjectList push 即 bump revision，next_serial 默认从 1 起（CHG-014 行为）。
    #[test]
    fn object_list_push_bumps_revision_and_starts_serial_at_one() {
        let mut ol = ObjectList::new();
        assert_eq!(ol.revision, 0);
        assert_eq!(ol.next_serial, 1);
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (0.0, 0.0),
                b: (1.0, 1.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        assert_eq!(ol.revision, 1);
        assert_eq!(ol.objects.len(), 1);
    }

    /// REQ-003：对象快照撤销/重做——undo 退一份、redo 进一份，空栈 false。
    #[test]
    fn object_list_undo_redo_roundtrip() {
        let mut ol = ObjectList::new();
        let line = |y| AnnoObject {
            shape: Shape::Line {
                a: (2.0, y),
                b: (60.0, y),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        ol.push(line(10.0));
        ol.push(line(20.0));
        assert_eq!(ol.objects.len(), 2);
        assert!(ol.undo());
        assert_eq!(ol.objects.len(), 1, "撤销退掉最近一件");
        assert!(ol.undo());
        assert_eq!(ol.objects.len(), 0);
        assert!(!ol.undo(), "空栈撤销 false");
        assert!(ol.redo());
        assert_eq!(ol.objects.len(), 1, "重做补回一件");
        assert!(ol.redo());
        assert_eq!(ol.objects.len(), 2);
        assert!(!ol.redo(), "重做到头 false");
    }

    /// REQ-003：新一次突变清空 redo 栈（撤到底再画一笔，之前的重做作废）。
    #[test]
    fn new_mutation_clears_redo() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (2.0, 2.0),
                b: (8.0, 8.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.undo();
        assert!(ol.redo(), "先有可重做的");
        ol.undo();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (3.0, 3.0),
                b: (9.0, 9.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        assert!(!ol.redo(), "新突变后 redo 应清空");
    }

    /// REQ-003：undo 栈长封 MAX_UNDO_ENTRIES(30)——31 笔 push 后栈只保留最近 30。
    #[test]
    fn undo_stack_caps_at_max_entries() {
        let mut ol = ObjectList::new();
        for i in 0..31 {
            ol.push(AnnoObject {
                shape: Shape::Line {
                    a: (0.0, i as f32),
                    b: (10.0, i as f32),
                    width: 2.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
                erased: vec![],
            });
        }
        assert_eq!(ol.undo.len(), MAX_UNDO_ENTRIES);
        assert!(ol.undo());
        assert_eq!(ol.objects.len(), 30);
    }

    /// REQ-003：空栈 undo/redo 不动不 bump revision。
    #[test]
    fn empty_stack_undo_redo_noop() {
        let mut ol = ObjectList::new();
        let rev = ol.revision;
        assert!(!ol.undo());
        assert!(!ol.redo());
        assert_eq!(ol.revision, rev, "空栈不动 revision");
    }

    /// REQ-003：铅笔整段一次 push = 一条快照，undo 一次整段消失。
    #[test]
    fn pencil_stroke_single_undo() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Pencil {
                points: vec![(1.0, 1.0), (5.0, 5.0), (9.0, 3.0)],
                width: 2.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        assert_eq!(ol.objects.len(), 1);
        assert!(ol.undo());
        assert_eq!(ol.objects.len(), 0, "整段铅笔一笔撤销");
    }

    /// REQ-005：橡皮画笔只给压到的对象加擦除痕迹，没压到的不动；序号自增走 push_serial。
    #[test]
    fn erase_pen_stamps_only_crossed_objects_and_serial_increments() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (10.0, 32.0),
                b: (54.0, 32.0),
                width: 4.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (5.0, 5.0),
                b: (15.0, 15.0),
                width: 3.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        // 沿那条线左半段擦：只压到线（objects[0]），没压到远处的小框
        ol.erase_pen(vec![(10.0, 32.0), (30.0, 32.0)], 12.0);
        assert_eq!(ol.objects[0].erased.len(), 1, "压到的线加了一条擦除痕迹");
        assert_eq!(ol.objects[1].erased.len(), 0, "没压到的小框不许加");
        // 擦除可撤销：undo 掉这条 erase
        assert!(ol.undo());
        assert_eq!(ol.objects[0].erased.len(), 0, "撤销把擦除痕迹退回");

        // 序号自增：连落两个，号 1、2，next_serial 到 3
        let mut ol2 = ObjectList::new();
        ol2.push_serial((20.0, 20.0), 14.0, RED);
        ol2.push_serial((40.0, 40.0), 14.0, RED);
        assert_eq!(ol2.next_serial, 3);
        match &ol2.objects[0].shape {
            Shape::Serial { number, .. } => assert_eq!(*number, 1),
            _ => panic!("应是 Serial"),
        }
        match &ol2.objects[1].shape {
            Shape::Serial { number, .. } => assert_eq!(*number, 2),
            _ => panic!("应是 Serial"),
        }
    }

    /// REQ-003：撤销或删掉一颗序号标之后，下一颗接回断口，不留跳号。
    /// （计数器若只往前走：落 ①② → 撤销 → 再落＝③，一串标号中间空出 ②。）
    #[test]
    fn serial_number_realigns_after_undo_and_delete() {
        let serials = |ol: &ObjectList| -> Vec<u32> {
            ol.objects
                .iter()
                .map(|o| match &o.shape {
                    Shape::Serial { number, .. } => *number,
                    _ => panic!("应全是 Serial"),
                })
                .collect()
        };
        let mut ol = ObjectList::new();
        ol.push_serial((10.0, 10.0), 14.0, RED);
        ol.push_serial((30.0, 30.0), 14.0, RED);
        assert_eq!(serials(&ol), vec![1, 2]);

        // 撤销掉 ② → 画面上只剩 ① → 再落一颗还是 ②
        assert!(ol.undo());
        ol.push_serial((50.0, 50.0), 14.0, RED);
        assert_eq!(serials(&ol), vec![1, 2], "撤销后重落的序号接回断口");
        assert_eq!(ol.next_serial, 3);

        // 删除键删掉最大那颗，同样不留断号
        assert!(ol.remove(1));
        ol.push_serial((70.0, 70.0), 14.0, RED);
        assert_eq!(serials(&ol), vec![1, 2], "删掉最大件后重落仍是 ②");

        // 全撤光重新来：从 1 起，不吃上一轮的号
        let mut ol2 = ObjectList::new();
        ol2.push_serial((10.0, 10.0), 14.0, RED);
        ol2.push_serial((20.0, 20.0), 14.0, RED);
        ol2.push_serial((30.0, 30.0), 14.0, RED);
        while ol2.undo() {}
        assert_eq!(ol2.objects.len(), 0);
        ol2.push_serial((40.0, 40.0), 14.0, RED);
        assert_eq!(serials(&ol2), vec![1], "撤到空画布后从 1 重新起");
    }

    /// REQ-005：擦除痕迹渲染后，被擦段变透明、没擦段还在（端到端 render 验证 erase_pen 生效）。
    #[test]
    fn erase_pen_makes_crossed_segment_transparent_in_render() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (10.0, 32.0),
                b: (54.0, 32.0),
                width: 4.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.erase_pen(vec![(10.0, 32.0), (30.0, 32.0)], 12.0);
        let layer = render(&ol.objects, &bg, &m);
        assert_eq!(layer.get_pixel(20, 32)[3], 0, "擦过段透明");
        assert!(layer.get_pixel(45, 32)[3] > 200, "没擦段还在");
    }

    /// REQ-005：擦半条箭头只留半条——擦口外的杆和箭头顶端都还在。
    #[test]
    fn erase_half_an_arrow_keeps_the_rest() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Arrow {
                from: (10.0, 32.0),
                to: (58.0, 32.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.erase_pen(vec![(10.0, 32.0), (26.0, 32.0)], 12.0);
        let layer = render(&ol.objects, &bg, &m);
        assert_eq!(layer.get_pixel(16, 32)[3], 0, "擦过的左段必须透明");
        assert!(layer.get_pixel(38, 32)[3] > 200, "擦口外的杆必须还在");
        assert!(layer.get_pixel(56, 32)[3] > 200, "箭头顶端必须还在");
    }

    /// H1：同一笔轨迹，对象 erased 的渲染与旧像素引擎逐段 erase 的结果一致——
    /// 透明度逐像素相等，凡可见处（alpha>0）RGBA 完全相等。全透明像素不比 RGB：
    /// 对象渲染把 tile 合成进空层时跳过 alpha=0 的像素，那里剩 [0,0,0,0]，
    /// 像素引擎则把已擦墨水的原色留在原地——两者都看不见，不是行为差异。
    #[test]
    fn erase_matches_pixel_engine_erase() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let pts = vec![(12.0, 30.0), (26.0, 33.0), (40.0, 31.0)];
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (10.0, 32.0),
                b: (54.0, 32.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.erase_pen(pts.clone(), 10.0);
        let obj_layer = render(&ol.objects, &bg, &m);

        let mut l = Layer::new(64, 64);
        l.line((10.0, 32.0), (54.0, 32.0), 4.0, RED);
        for seg in pts.windows(2) {
            l.erase(seg[0], seg[1], 5.0);
        }
        for y in 0..64u32 {
            for x in 0..64u32 {
                let a = obj_layer.get_pixel(x, y);
                let b = l.image.get_pixel(x, y);
                assert_eq!(a[3], b[3], "({x},{y}) 透明度必须一致");
                if a[3] > 0 {
                    assert_eq!(a, b, "({x},{y}) 可见像素必须完全一致");
                }
            }
        }
    }

    /// REQ-005：一笔划过两件对象＝一次突变＝一条快照，撤一次两件同时复原。
    #[test]
    fn erase_stroke_across_two_objects_undoes_as_one() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let mut ol = ObjectList::new();
        for y in [20.0, 24.0] {
            ol.push(AnnoObject {
                shape: Shape::Line {
                    a: (8.0, y),
                    b: (56.0, y),
                    width: 4.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
                erased: vec![],
            });
        }
        let before = render(&ol.objects, &bg, &m);
        let undo_len = ol.undo.len();

        ol.erase_pen(vec![(20.0, 22.0), (34.0, 22.0)], 14.0);
        assert_eq!(ol.undo.len(), undo_len + 1, "一次拖只压一条快照");
        assert_eq!(ol.objects[0].erased.len(), 1);
        assert_eq!(ol.objects[1].erased.len(), 1);
        let erased = render(&ol.objects, &bg, &m);
        assert_eq!(erased.get_pixel(26, 20)[3], 0);
        assert_eq!(erased.get_pixel(26, 24)[3], 0);

        assert!(ol.undo());
        assert!(ol.objects.iter().all(|o| o.erased.is_empty()));
        assert_eq!(render(&ol.objects, &bg, &m), before, "撤一次两件逐像素复原");
        assert!(ol.redo());
        assert_eq!(
            render(&ol.objects, &bg, &m),
            erased,
            "重做把那一笔擦除整个复现"
        );
    }

    /// REQ-005：橡皮矩形模式——只压到的对象加痕迹，区内擦穿、区外还在，撤一次整块复原。
    #[test]
    fn erase_rect_punches_a_hole_only_on_crossed_objects() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 64);
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (8.0, 32.0),
                b: (56.0, 32.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (44.0, 4.0),
                b: (60.0, 16.0),
                width: 3.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        let before = render(&ol.objects, &bg, &m);
        let undo_len = ol.undo.len();

        ol.erase_rect((14.0, 26.0), (30.0, 40.0));
        assert_eq!(ol.undo.len(), undo_len + 1, "一次矩形擦＝一条快照");
        assert_eq!(ol.objects[0].erased.len(), 1, "压到的线加痕迹");
        assert_eq!(ol.objects[1].erased.len(), 0, "没压到的框不加痕迹");
        let hole = render(&ol.objects, &bg, &m);
        assert_eq!(hole.get_pixel(20, 32)[3], 0, "区内被擦穿");
        assert!(hole.get_pixel(40, 32)[3] > 200, "区外那段线还在");

        assert!(ol.undo());
        assert_eq!(render(&ol.objects, &bg, &m), before, "撤掉后逐像素复原");
    }

    /// REQ-005：划过空白什么都不做——不留痕迹、不压快照、不动 revision。
    #[test]
    fn erase_pen_on_blank_area_pushes_nothing() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (5.0, 5.0),
                b: (15.0, 15.0),
                width: 3.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        let revision = ol.revision;
        let undo_len = ol.undo.len();
        ol.erase_pen(vec![(40.0, 40.0), (50.0, 40.0)], 8.0);
        assert_eq!(ol.objects[0].erased.len(), 0, "没压到不许留痕迹");
        assert_eq!(ol.undo.len(), undo_len, "空擦不许压快照");
        assert_eq!(ol.revision, revision, "空擦不许动 revision");
    }

    /// REQ-005：橡皮只吃新画的对象层——图上已烧录的旧像素一个擦不掉。
    #[test]
    fn erase_never_touches_the_burned_base() {
        let Ok(m) = FileMetrics::open() else { return };
        let burnt = image::Rgba([7, 14, 21, 255]);
        let mut base = RgbaImage::from_pixel(64, 64, image::Rgba([30, 60, 120, 255]));
        for x in 8..24 {
            base.put_pixel(x, 32, burnt);
        }
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Line {
                a: (6.0, 32.0),
                b: (58.0, 32.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.erase_pen(vec![(10.0, 32.0), (20.0, 32.0)], 16.0);
        let layer = render(&ol.objects, &base, &m);
        assert_eq!(layer.get_pixel(14, 32)[3], 0, "擦口处标注层必须透明");
        composite_into(&mut base, &layer, 0, 0);
        for x in 8..24 {
            assert_eq!(*base.get_pixel(x, 32), burnt, "烧录在底图上的旧标注擦不掉");
        }
    }

    /// REQ-002：涂抹式马赛克——笔迹经过的方块被背景盒式平均填成不透明，笔迹外透明。
    #[test]
    fn brush_mosaic_pixelates_where_the_stroke_passes() {
        let Ok(m) = FileMetrics::open() else { return };
        let mut bg = RgbaImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let v = if x < 32 { 0 } else { 255 };
                bg.put_pixel(x, y, image::Rgba([v, v, v, 255]));
            }
        }
        let obj = AnnoObject {
            shape: Shape::Mosaic {
                points: vec![(8.0, 20.0), (28.0, 20.0)],
                width: 8.0,
                block: 8,
            },
            erased: vec![],
        };
        let layer = render(&[obj], &bg, &m);
        assert_eq!(layer.get_pixel(16, 20)[3], 255, "涂到的块必须不透明");
        assert_eq!(layer.get_pixel(48, 20)[3], 0, "笔迹没到的右侧透明");
        assert_eq!(layer.get_pixel(16, 60)[3], 0, "笔迹上下方透明");
    }

    /// REQ-006：控制点个数与类型相符——框 4 角、直线/箭头 2 端点，其余（铅笔/马赛克/序号/文字）为空。
    #[test]
    fn control_points_match_shape() {
        let rect = AnnoObject {
            shape: Shape::Rect {
                a: (40.0, 10.0),
                b: (10.0, 30.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        // 即便 a>b 交叉，控制点也按 min/max 归一成左上→右上→右下→左下
        assert_eq!(
            rect.control_points(),
            vec![(10.0, 10.0), (40.0, 10.0), (40.0, 30.0), (10.0, 30.0)]
        );
        let line = AnnoObject {
            shape: Shape::Line {
                a: (1.0, 2.0),
                b: (3.0, 4.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        assert_eq!(line.control_points(), vec![(1.0, 2.0), (3.0, 4.0)]);
        let arrow = AnnoObject {
            shape: Shape::Arrow {
                from: (5.0, 5.0),
                to: (9.0, 9.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        assert_eq!(arrow.control_points(), vec![(5.0, 5.0), (9.0, 9.0)]);
        let pencil = AnnoObject {
            shape: Shape::Pencil {
                points: vec![(1.0, 1.0), (2.0, 2.0)],
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        assert!(pencil.control_points().is_empty(), "铅笔只整体移动，无角点");
        let mosaic = AnnoObject {
            shape: Shape::Mosaic {
                points: vec![(1.0, 1.0), (2.0, 2.0)],
                width: 8.0,
                block: 8,
            },
            erased: vec![],
        };
        assert!(mosaic.control_points().is_empty(), "涂抹式马赛克无角点");
    }

    /// REQ-006：拖控制点改形。框改对应边、直线/箭头改端点，越界索引返回 false 不改；无角点形状返回 false。
    #[test]
    fn drag_control_resizes_shape() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (10.0, 10.0),
                b: (40.0, 30.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        // 拖右下角（索引 2）到 (60,50)
        assert!(ol.objects[0].drag_control(2, (60.0, 50.0)));
        match &ol.objects[0].shape {
            Shape::Rect { a, b, .. } => {
                assert_eq!(*a, (10.0, 10.0), "左上角不动");
                assert_eq!(*b, (60.0, 50.0), "右下角跟到手");
            }
            _ => panic!("应是 Rect"),
        }
        // 索引越界不改
        assert!(!ol.objects[0].drag_control(9, (0.0, 0.0)));

        let mut line = AnnoObject {
            shape: Shape::Line {
                a: (1.0, 2.0),
                b: (3.0, 4.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        assert!(line.drag_control(0, (7.0, 8.0)));
        match &line.shape {
            Shape::Line { a, b, .. } => {
                assert_eq!(*a, (7.0, 8.0));
                assert_eq!(*b, (3.0, 4.0), "另一端不动");
            }
            _ => panic!("应是 Line"),
        }

        let mut pencil = AnnoObject {
            shape: Shape::Pencil {
                points: vec![(1.0, 1.0)],
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        assert!(
            !pencil.drag_control(0, (9.0, 9.0)),
            "铅笔无角点，改形应返回 false"
        );
    }

    /// REQ-005（W-16.1 那一格）：拖控制点拉长被擦对象时，透明缺口按同一份变换跟着几何走——
    /// 既不留在原地，也不整件消失。这条箭头是水平的，包围盒零高：纵向必须不动，且不许出 NaN。
    #[test]
    fn erase_hole_follows_the_geometry_when_resizing() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(128, 64);
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Arrow {
                from: (10.0, 32.0),
                to: (58.0, 32.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        ol.erase_pen(vec![(34.0, 32.0)], 12.0);
        assert_eq!(ol.objects[0].erased.len(), 1, "擦在杆上");
        let before = render(&ol.objects, &bg, &m);
        assert_eq!(before.get_pixel(34, 32)[3], 0, "拉长之前洞在 34");

        // 箭头尾端 58 → 106：杆长 48 变 96，缺口按同一比例挪到 58
        assert!(ol.objects[0].drag_control(1, (106.0, 32.0)));
        match &ol.objects[0].erased[0] {
            EraseStamp::Pen { points, width } => {
                assert_eq!(
                    points.as_slice(),
                    &[(58.0, 32.0)],
                    "缺口跟着几何走，不留在原地"
                );
                assert_eq!(*width, 12.0, "橡皮粗细不跟着缩放");
            }
            _ => panic!("应是 Pen 痕迹"),
        }
        let grown = render(&ol.objects, &bg, &m);
        assert_eq!(grown.get_pixel(58, 32)[3], 0, "拉长后洞在新位置");
        assert!(grown.get_pixel(34, 32)[3] > 200, "老位置那段杆补回来了");
        assert!(grown.get_pixel(70, 32)[3] > 200, "新拉长那段有墨");
    }

    /// REQ-005：换大小档也是"缩放被擦对象"（序号吃半径、文字吃字号，走的是同一段 `set_style`）——
    /// 洞离圆心的距离一起放大；而只换颜色（形状没动）那一趟，痕迹一个数都不许变。
    #[test]
    fn erase_hole_scales_with_badge_size_but_not_with_color_only() {
        let mut badge = AnnoObject {
            shape: Shape::Serial {
                center: (60.0, 60.0),
                radius: 14.0,
                number: 1,
                color: RED,
            },
            erased: vec![EraseStamp::Pen {
                points: vec![(66.0, 60.0)],
                width: 9.0,
            }],
        };
        badge.set_style(28.0, RED, None);
        match &badge.erased[0] {
            EraseStamp::Pen { points, .. } => assert_eq!(
                points.as_slice(),
                &[(72.0, 60.0)],
                "半径翻倍，洞离圆心的距离也翻倍"
            ),
            _ => panic!("应是 Pen 痕迹"),
        }

        let mut rect = AnnoObject {
            shape: Shape::Rect {
                a: (10.0, 10.0),
                b: (40.0, 30.0),
                width: 2.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![EraseStamp::Rect {
                a: (12.0, 12.0),
                b: (20.0, 18.0),
            }],
        };
        let before = rect.erased.clone();
        rect.set_style(2.0, [0, 0, 255, 255], None);
        assert_eq!(rect.erased, before, "只换颜色不许碰痕迹");
    }

    /// REQ-006：选中后改样式——矩形/线/箭头/铅笔改宽+色，文字改字号+色，
    /// **序号改半径+色**（用户 2026-11-23 拍板"顺手修"：上一版序号只改色，
    /// 属性那一颗里的"大小"对它是摆设），马赛克不动。
    #[test]
    fn set_style_applies_per_shape() {
        let blue = [0, 0, 255, 255];
        let mut rect = AnnoObject {
            shape: Shape::Rect {
                a: (0.0, 0.0),
                b: (9.0, 9.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        rect.set_style(6.0, blue, None);
        match &rect.shape {
            Shape::Rect { width, color, .. } => {
                assert_eq!(*width, 6.0);
                assert_eq!(*color, blue);
            }
            _ => unreachable!(),
        }
        let mut text = AnnoObject {
            shape: Shape::Text {
                at: (1.0, 1.0),
                text: "hi".into(),
                font_size: 20.0,
                color: RED,
            },
            erased: vec![],
        };
        text.set_style(32.0, blue, None);
        match &text.shape {
            Shape::Text {
                font_size, color, ..
            } => {
                assert_eq!(*font_size, 32.0, "文字的 width 槽即字号");
                assert_eq!(*color, blue);
            }
            _ => unreachable!(),
        }
        let mut serial = AnnoObject {
            shape: Shape::Serial {
                center: (1.0, 1.0),
                radius: 14.0,
                number: 1,
                color: RED,
            },
            erased: vec![],
        };
        serial.set_style(18.0, blue, None);
        match &serial.shape {
            Shape::Serial { radius, color, .. } => {
                assert_eq!(*color, blue, "序号改色");
                assert_eq!(*radius, 18.0, "序号的 width 槽即半径——选中改大小要真能改");
            }
            _ => unreachable!(),
        }
    }

    /// REQ-006/REQ-007：列表级改形 bump revision；删除压快照可撤销，越界返回 false。
    #[test]
    fn resize_and_remove_bump_revision_and_undo() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (10.0, 10.0),
                b: (40.0, 30.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        let rev = ol.revision;
        ol.begin_move(); // 改形前压快照
        assert!(ol.resize_object(0, 2, (60.0, 50.0)), "有角点形状改形成功");
        assert!(ol.revision > rev, "改形要 bump revision 触发重渲染");
        assert!(
            !ol.resize_object(99, 0, (0.0, 0.0)),
            "越界下标改形返回 false"
        );

        // 删除：压快照 → 移除 → 可 undo 找回
        let count_before = ol.objects.len();
        assert!(ol.remove(0));
        assert_eq!(ol.objects.len(), count_before - 1);
        assert!(ol.undo(), "删除可撤销");
        assert_eq!(ol.objects.len(), count_before, "撤销把对象找回来");
        assert!(!ol.remove(5), "越界删除返回 false");
    }

    /// REQ-006/T-005：改样式一次＝一条撤销；同值不改、也不吃撤销条数（防空点击稀释 undo 栈）。
    #[test]
    fn restyle_applies_once_and_ignores_noop() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (0.0, 0.0),
                b: (10.0, 10.0),
                width: 2.0,
                color: RED,

                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        let blue = [0, 0, 255, 255];
        let rev = ol.revision;
        assert!(ol.restyle(0, 6.0, blue, None), "改了宽度与颜色应返回 true");
        assert!(ol.revision > rev);
        assert!(ol.undo(), "一次改样式＝一条撤销");
        match &ol.objects[0].shape {
            Shape::Rect { width, color, .. } => {
                assert_eq!(*width, 2.0, "撤销回到改前宽");
                assert_eq!(*color, RED, "撤销回到改前色");
            }
            _ => unreachable!(),
        }
        // 撤销栈顶那一条现在是刚才样式改动前的快照；再点同值不应新增撤销条数
        let entries_before = ol.undo.len();
        assert!(!ol.restyle(0, 2.0, RED, None), "同值不该改");
        assert_eq!(ol.undo.len(), entries_before, "同值不吃撤销条数");
    }

    /// REQ-006/T-005：文字二次编辑＝就地换内容，位置/字号/颜色不动，一次＝一条撤销；非文字件不许改。
    #[test]
    fn set_text_edits_in_place_and_undoes() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Text {
                at: (30.0, 40.0),
                text: "旧字".into(),
                font_size: 22.0,
                color: RED,
            },
            erased: vec![],
        });
        assert!(ol.set_text(0, "新字".into()));
        match &ol.objects[0].shape {
            Shape::Text {
                at,
                text,
                font_size,
                color,
            } => {
                assert_eq!(text, "新字");
                assert_eq!(*at, (30.0, 40.0), "位置不动");
                assert_eq!(*font_size, 22.0, "字号不动");
                assert_eq!(*color, RED, "颜色不动");
            }
            _ => unreachable!(),
        }
        assert!(ol.undo());
        match &ol.objects[0].shape {
            Shape::Text { text, .. } => assert_eq!(text, "旧字", "撤销找回旧内容"),
            _ => unreachable!(),
        }
        // 非文字件：false 且不压快照
        ol.push_serial((1.0, 1.0), 10.0, RED);
        let entries = ol.undo.len();
        assert!(!ol.set_text(1, "x".into()), "序号件不是文字，不许 set_text");
        assert_eq!(ol.undo.len(), entries, "失败不压快照");
    }

    /// REQ-003（H1 的另一半）：Solid **原样返回那一条**，一段都不多切——
    /// 落墨路径上"多切一刀"就会在接缝处重新铺像素，逐像素相等当场破。
    #[test]
    fn solid_style_returns_the_single_original_segment() {
        let segs = dash_segments((2.0, 4.0), (62.0, 4.0), LineStyle::Solid, 4.0);
        assert_eq!(segs, vec![((2.0, 4.0), (62.0, 4.0))], "实线不许被切");
        // 零长段（点状落墨）也不能被切成空列表，否则单点铅笔迹会消失
        assert_eq!(
            dash_segments((5.0, 5.0), (5.0, 5.0), LineStyle::Dashed, 4.0),
            vec![((5.0, 5.0), (5.0, 5.0))],
            "零长段原样返回"
        );
    }

    /// REQ-003：段长以**粗细为基数**生成——宽度翻倍（含屏幕 scale 翻倍）段长跟着翻倍，
    /// 同一条线上切出的段数因此减半，视觉密度与屏幕分辨率无关（design HYPOTHESIS 那条）。
    #[test]
    fn dash_pattern_scales_with_the_stroke_width() {
        let fine = dash_segments((0.0, 0.0), (100.0, 0.0), LineStyle::Dashed, 4.0);
        let thick = dash_segments((0.0, 0.0), (100.0, 0.0), LineStyle::Dashed, 8.0);
        assert!(fine.len() > thick.len(), "更粗→段更长→段数更少");
        assert_eq!(fine[0].1.0 - fine[0].0.0, 16.0, "实段 = 4×粗细档");
        assert_eq!(thick[0].1.0 - thick[0].0.0, 32.0, "宽度翻倍实段也翻倍");
        // 点线比虚线碎；长短划是四段一循环，段数最多
        let dotted = dash_segments((0.0, 0.0), (100.0, 0.0), LineStyle::Dotted, 4.0);
        let dashdot = dash_segments((0.0, 0.0), (100.0, 0.0), LineStyle::DashDot, 4.0);
        assert!(dotted.len() > fine.len(), "点线更碎");
        assert!(dashdot.len() > fine.len(), "长短划含点，段数也多");
        // 段不许越界：每段都落在原线段范围内
        for (s, e) in &dashdot {
            assert!(s.0 >= 0.0 && e.0 <= 100.0, "切段越界：{s:?}→{e:?}");
        }
    }

    /// REQ-003 端到端：虚线**真的留出空档**，实线不留（同一条线同一粗细，只差样式）。
    /// 这是"样式只在控件里存在、落墨没接上"那种假实装的判据。
    #[test]
    fn dashed_render_leaves_gaps_that_solid_does_not() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(64, 8);
        let line = |style: LineStyle| AnnoObject {
            shape: Shape::Line {
                a: (2.0, 4.0),
                b: (62.0, 4.0),
                width: 4.0,
                color: RED,
                style,
            },
            erased: vec![],
        };
        let solid = render(&[line(LineStyle::Solid)], &bg, &m);
        let dashed = render(&[line(LineStyle::Dashed)], &bg, &m);
        // 实线沿程每像素都带墨（端点角上可能差一两像素，取中段）
        for x in 20..45 {
            assert_eq!(solid.get_pixel(x, 4)[3], 255, "实线 {x} 处不该有空档");
        }
        // 虚线：实段处有墨、空档处透明，两种都出现才算接上了
        assert_eq!(dashed.get_pixel(5, 4)[3], 255, "第一段是实段");
        assert_eq!(dashed.get_pixel(25, 4)[3], 0, "18..30 该是空档");
        assert_eq!(dashed.get_pixel(33, 4)[3], 255, "第二段实段又出现");
    }

    /// REQ-003/REQ-004：选中对象改样式——`style` 传 `Some` 才动样式，传 `None` 只动粗细颜色，
    /// 同值不压快照（与 restyle 那条纪律一致）。
    #[test]
    fn style_change_is_opt_in_and_undoable() {
        let mut ol = ObjectList::new();
        ol.push(AnnoObject {
            shape: Shape::Rect {
                a: (0.0, 0.0),
                b: (20.0, 20.0),
                width: 4.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        });
        // 只改粗细：样式必须原样留着
        assert!(ol.restyle(0, 8.0, RED, None));
        match &ol.objects[0].shape {
            Shape::Rect { width, style, .. } => {
                assert_eq!(*width, 8.0);
                assert_eq!(*style, LineStyle::Solid, "没让改样式就不许动");
            }
            _ => unreachable!(),
        }
        // 改样式：一次一条撤销
        let entries = ol.undo.len();
        assert!(ol.restyle(0, 8.0, RED, Some(LineStyle::Dashed)));
        assert_eq!(ol.undo.len(), entries + 1, "改样式压一条撤销");
        match &ol.objects[0].shape {
            Shape::Rect { style, .. } => assert_eq!(*style, LineStyle::Dashed),
            _ => unreachable!(),
        }
        ol.undo();
        match &ol.objects[0].shape {
            Shape::Rect { style, .. } => assert_eq!(*style, LineStyle::Solid, "撤销退回样式"),
            _ => unreachable!(),
        }
        // 同值再点一次：不压快照
        let entries = ol.undo.len();
        assert!(
            !ol.restyle(0, 8.0, RED, Some(LineStyle::Solid)),
            "同值不算改"
        );
        assert_eq!(ol.undo.len(), entries, "同值不吃撤销条数");
    }
    /// 那条 0.6 平估如今只剩"这台机器打不开本机字体"的退路还在用（宽度本身改走真字体，见
    /// [`text_advance`]）。断言挂在退路上，与本机装了什么字体无关：用户 2026-11-19 拍到
    /// "选中框比文本本身小太多"，根因就是中文也按拉丁的 0.6 量。
    #[test]
    fn estimate_treats_cjk_as_full_width() {
        assert_eq!(estimate_advance_em('你'), 1.0, "汉字占满一个 em");
        assert_eq!(estimate_advance_em('，'), 1.0, "全角标点同档");
        assert_eq!(estimate_advance_em('ｍ'), 1.0, "全角拉丁字母同档");
        assert_eq!(estimate_advance_em('a'), 0.6);
        // 0.6 与 1.0 的累加有浮点尾差，混排那条按近似判
        assert!(
            (estimate_advance_em('h') + estimate_advance_em('i') + estimate_advance_em('你') - 2.2)
                .abs()
                < 1e-3,
            "混排各自累加：0.6+0.6+1.0"
        );
    }
    /// **命中盒的宽＝落墨的宽**：`text_advance` 量的必须与 `paint_shape` 拿去建行盒的
    /// `metrics.text_width` 是同一个数（同一条 `advance`）。差一丁点都会变成"看得见却点不中"
    /// 或"选中框切掉半截字"，所以这里逐串对死，而不是像以前那样只声明"允许差几个像素"。
    /// 字体打不开的机器上这条整体跳过——那条退路由 [`estimate_treats_cjk_as_full_width`] 盯。
    #[test]
    fn text_advance_matches_the_font_that_paints() {
        let Ok(m) = FileMetrics::open() else { return };
        for text in [
            "你好啊，我谢谢你",
            "MMMMWWWW",
            "iiiiil",
            "The quick brown fox",
            "0123456789",
            "!!!!..,,",
            "ｍｍｍｗｗｗｗ",
            "甲乙丙丁abcdefg",
        ] {
            for fs in TEXT_SIZE {
                let got = text_advance(text) * fs;
                let painted = m.text_width(text, fs);
                assert!(
                    (got - painted).abs() < 0.01,
                    "「{text}」字号 {fs}：命中盒算出 {got:.3}，落墨按 {painted:.3} 挪笔"
                );
            }
        }
        // 真字体里全角也是整整一个 em（2026-11-19 那条教训在真度量下同样成立）
        assert!((text_advance("你好啊，我谢谢你") - 8.0).abs() < 1e-3);
    }
    /// 文字选中框的两个方向都要：**有墨一列不许掉在盒外**（旧的 0.6 平估下 `MMMMWWWW` 字号 14
    /// 真实占 7.52 em 却只估 4.8 em——量到墨 x 6..110 对盒 x 6..73.2，37 像素的墨落在盒右之外：
    /// 点那半截字＝当成空白新建、选中框把字切掉、矩形橡皮也擦不到）；**盒也不许比字松出一大截**
    /// （反方向 `iiiiil` 字号 14 真实 1.2 em 估成 3.6 em，量到盒 x 6..56.4 对墨 x 6..21——
    /// 挨着字的那 35 像素空白成了它的命中区）。
    /// 松紧上限取 `0.2 × 字号 + 1`：全角拉丁字母（ｍ/ｗ）本身在 em 盒里居中、两侧各留一成，
    /// 是这批样本里最松的一档（字号 28 量到右松 5.0 像素＝0.18 em；最紧的一档 `The quick brown fox`
    /// 字号 20 右松 0.1）。只核横向：纵向那两条是 [`text_hit_box_covers_every_inked_row`]
    /// （有墨行都在盒内）与 [`multiline_geometry_has_a_single_source`]（行高同源）。
    #[test]
    fn text_box_hugs_the_glyphs_it_paints() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(900, 120);
        for text in [
            "你好啊，我谢谢你",
            "MMMMWWWW",
            "iiiiil",
            "The quick brown fox",
            "0123456789",
            "!!!!..,,",
            "ｍｍｍｗｗｗｗ",
            "甲乙丙丁abcdefg",
        ] {
            for fs in TEXT_SIZE {
                let obj = AnnoObject {
                    shape: Shape::Text {
                        at: (6.0, 6.0),
                        text: text.into(),
                        font_size: fs,
                        color: RED,
                    },
                    erased: vec![],
                };
                let layer = render(std::slice::from_ref(&obj), &bg, &m);
                let mut ix0 = f32::INFINITY;
                let mut ix1 = f32::NEG_INFINITY;
                for (x, _, p) in layer.enumerate_pixels() {
                    if p[3] > 0 {
                        ix0 = ix0.min(x as f32);
                        ix1 = ix1.max(x as f32);
                    }
                }
                assert!(
                    ix0 <= ix1,
                    "「{text}」字号 {fs} 一个像素都没落，样本本身失效"
                );
                let (bx0, _, bx1, _) = obj.ink_box();
                assert!(
                    ix0 >= bx0 - 1.0 && ix1 <= bx1 + 1.0,
                    "「{text}」字号 {fs}：墨 x {ix0}..{ix1} 掉出落墨盒 x {bx0}..{bx1}"
                );
                let slack = 0.2 * fs + 1.0;
                assert!(
                    ix0 <= bx0 + slack && ix1 >= bx1 - slack,
                    "「{text}」字号 {fs}：盒 x {bx0}..{bx1} 对墨 x {ix0}..{ix1} 松出一截"
                );
            }
        }
    }
    /// 用户 2026-11-19 那一下的**行为**版：点在字上必须命中这一件，不许当成空白新建。
    /// 当时宽度按码位估，中文只有真宽的一半多；改走真字体后连宽字母的右半截也进了盒
    /// （`MMMMWWWW` 起笔 x=10、字号 20：旧估算盒右只到 106，按真实推进盒右到 160）。
    /// 盒右之外仍要判不中——这条钉的是"宽度改完不许把命中区也一起吹大"。
    #[test]
    fn points_on_glyphs_hit_the_object() {
        let text_at = |text: &str| AnnoObject {
            shape: Shape::Text {
                at: (10.0, 20.0),
                text: text.into(),
                font_size: 20.0,
                color: RED,
            },
            erased: vec![],
        };
        let cjk = text_at("你好啊，我谢谢你");
        let (x0, y0, x1, _y1) = cjk.bbox();
        assert_eq!((x0, y0), (10.0, 20.0));
        assert!(x1 - x0 > 4.8 * 20.0, "必须明显宽于旧的 0.6 估算");
        assert!(cjk.hit_dist((150.0, 28.0)) <= 1.0, "点在右半段应命中");
        let wide = text_at("MMMMWWWW");
        if FileMetrics::open().is_ok() {
            // 字体打不开的机器走 [`estimate_advance_em`]，宽度仍是 0.6 平估，那一档不该判它
            assert!(
                wide.hit_dist((150.0, 28.0)) <= 1.0,
                "点在宽字母右半截应命中（旧宽度下那里在盒外）"
            );
        }
        let (wx0, _, wx1, _) = wide.bbox();
        assert!(wx0 < wx1, "宽度不该塌成零");
        assert!(
            wide.hit_dist((wx1 + 30.0, 28.0)) > 1.0,
            "盒右之外不该命中（盒随字宽走，不能顺带把命中区吹大）"
        );
    }

    /// 消重影：`render_excluding` 只跳过指名的那一件；None 与越界都必须与 `render`
    /// **逐像素相同**（不许出现第二套渲染算法）。
    #[test]
    fn render_excluding_skips_only_the_named_object() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(80, 40);
        let rect = |x: u32| AnnoObject {
            shape: Shape::Rect {
                a: (x as f32, 5.0),
                b: (x as f32 + 20.0, 30.0),
                width: 2.0,
                color: RED,
                style: LineStyle::Solid,
            },
            erased: vec![],
        };
        let objs = vec![rect(5), rect(50)];
        let all = render(&objs, &bg, &m);
        let hidden = render_excluding(&objs, Some(0), &bg, &m);
        assert_eq!(all.get_pixel(5, 17)[3], 255, "跳过前左边有墨");
        assert_eq!(hidden.get_pixel(5, 17)[3], 0, "跳过的那件不许有墨");
        assert_eq!(hidden.get_pixel(50, 17)[3], 255, "另一件不许被牵连");
        assert_eq!(
            render_excluding(&objs, None, &bg, &m).as_raw(),
            all.as_raw()
        );
        assert_eq!(
            render_excluding(&objs, Some(99), &bg, &m).as_raw(),
            all.as_raw(),
            "越界 hide 不许把整层清空"
        );
    }
    /// REQ-003：拆行必须用 `split('\n')`——**空行要占位**。`lines()` 会把尾随空行吞掉，
    /// 用户按下的回车就凭空少了。
    #[test]
    fn text_lines_keeps_blank_lines() {
        assert_eq!(text_lines("a\n\nb"), vec!["a", "", "b"], "中间空行保留");
        assert_eq!(
            text_lines("a\n\n"),
            vec!["a", "", ""],
            "尾随空行也保留（lines() 会吞）"
        );
        assert_eq!(text_lines("abc"), vec!["abc"], "没有回车就还是一行");
    }

    /// REQ-003/REQ-004：几何一处定义——宽取最宽行，高 = **行数 × 行高**（spec.md:82 原话，
    /// 行高 = 字号 × `LINE_HEIGHT_RATIO`，与逐行落墨推进的那个量同式）。
    #[test]
    fn text_layout_height_is_line_count_times_line_height() {
        // 单行：宽还是全角 1 em／半角 0.6 em 的累加；高是一个行高，不是一个字号
        let (_, w1, h1) = text_layout("你好", 20.0);
        assert_eq!(
            (w1, h1),
            (2.0 * 20.0, 20.0 * LINE_HEIGHT_RATIO),
            "单行高=行高"
        );
        // 多行：两行（一个回车）⇒ 高 = 2 × 行高；宽取最宽那一行（第二行 2 全角 > 第一行 1 全角）
        let (_, w2, h2) = text_layout("你\n好好", 20.0);
        assert_eq!(h2, 2.0 * 20.0 * LINE_HEIGHT_RATIO, "两行高");
        assert_eq!(w2, 2.0 * 20.0, "宽取最宽行");
    }

    /// REQ-003 端到端：多行逐行落墨，**空行那一档没墨**（占位但不画）。
    #[test]
    fn multiline_paints_rows_and_leaves_the_blank_one_empty() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(120, 120);
        let fs = 20.0;
        let obj = AnnoObject {
            shape: Shape::Text {
                at: (4.0, 4.0),
                text: "一二三\n\n四五六".into(),
                font_size: fs,
                color: RED,
            },
            erased: vec![],
        };
        let layer = render(&[obj], &bg, &m);
        let line_h = m.line_height(fs);
        let inked = |y0: f32, y1: f32| -> bool {
            (y0 as u32..y1 as u32)
                .flat_map(|y| (6u32..110u32).map(move |x| (x, y)))
                .any(|(x, y)| layer.get_pixel(x, y)[3] > 0)
        };
        let band = |i: usize| {
            (
                4.0 + i as f32 * line_h + 2.0,
                4.0 + (i + 1) as f32 * line_h - 2.0,
            )
        };
        let (a0, a1) = band(0);
        let (b0, b1) = band(1);
        let (c0, c1) = band(2);
        assert!(inked(a0, a1), "第一行必须有墨");
        assert!(inked(c0, c1), "第三行必须有墨（空行把它顶下去了）");
        assert!(!inked(b0, b1), "空行那一档不许有墨");
    }

    /// REQ-004 的落地判据：**凡是有墨的那一行，都必须在盒内**。逐行渲染后量出真正落了墨的
    /// 行号，再对包围盒——行高算成字号时（20pt 三行：墨到第 73 行、盒只到 64），最后一行
    /// 底下那一截就是"看得见却点不中"，用户点它当成空白新建了一件。
    /// 顺带钉住同源：估算用的行高必须等于落墨那侧的 `metrics.line_height`，两处一旦分岔先红。
    /// 只核纵向：横向由 [`text_box_hugs_the_glyphs_it_paints`] 双向盯（含住墨＋贴住墨），两条各管一轴。
    #[test]
    fn text_hit_box_covers_every_inked_row() {
        let Ok(m) = FileMetrics::open() else { return };
        assert_eq!(
            m.line_height(20.0),
            20.0 * LINE_HEIGHT_RATIO,
            "落墨的行高与几何估算必须同一个算法"
        );
        let fs = 20.0;
        for lines in 1..=3usize {
            let text = (0..lines)
                .map(|i| format!("第{i}行字"))
                .collect::<Vec<_>>()
                .join("\n");
            let obj = AnnoObject {
                shape: Shape::Text {
                    at: (4.0, 4.0),
                    text,
                    font_size: fs,
                    color: RED,
                },
                erased: vec![],
            };
            let bg = RgbaImage::new(200, 200);
            let layer = render(std::slice::from_ref(&obj), &bg, &m);
            let inked: Vec<u32> = (0..200u32)
                .filter(|y| (0..200u32).any(|x| layer.get_pixel(x, *y)[3] > 0))
                .collect();
            assert!(
                !inked.is_empty(),
                "{lines} 行样本自己就得有墨，不然这条什么也没锁"
            );
            let (_, y0, _, y1) = obj.bbox();
            for &y in &inked {
                assert!(
                    y as f32 >= y0 - 1.0 && y as f32 <= y1,
                    "{lines} 行文字：第 {y} 行有墨却在盒外（盒 y {y0}..{y1}）"
                );
            }
        }
    }

    /// REQ-004：点在**第二行**上要算命中（旧的一行盒那里落在盒外，会被当成空白新建）。
    #[test]
    fn hit_test_reaches_the_second_line() {
        let obj = AnnoObject {
            shape: Shape::Text {
                at: (10.0, 10.0),
                text: "你好\n世界".into(),
                font_size: 20.0,
                color: RED,
            },
            erased: vec![],
        };
        // 盒 = 宽 2 全角 = 40、高 = 2 行 × 行高(25) = 50 ⇒ (10,10)..(50,60)：第二行中段必须在盒内
        assert!(obj.hit_dist((20.0, 30.0)) <= 1.0, "点在第二行应命中");
        // 盒底 60，再往下才是盒外（那里没有第三行）
        assert!(obj.hit_dist((20.0, 68.0)) > 1.0, "盒外不该命中");
    }
    /// **形状核查（REQ-003/REQ-004）**：多行几何**只许有一处定义**。落墨、命中、包围盒
    /// 分头算的话，改一处忘一处就会出现"看得见却点不中"或"点第二行当成新建"——
    /// 这类错无头用例很容易各测各的、集体漏掉，所以钉在源码形状上。
    #[test]
    fn multiline_geometry_has_a_single_source() {
        let body = crate::system::implementation_lines(include_str!("annotate.rs"));
        // 命中与包围盒都读 text_layout（同一处定义）
        assert_eq!(
            body.matches("text_layout(text, *font_size)").count(),
            2,
            "hit_dist 与 bbox 必须都走 text_layout（各算一次就是两套几何）"
        );
        // 落墨读 text_lines，而不是自己 split 或 lines()
        assert!(
            body.contains("text_lines(t).iter().enumerate()"),
            "落墨必须按 text_lines 逐行"
        );
        // 拆行只许有一处实现：`split('\n')` 在整文件里只能出现一次（就在 text_lines 里）。
        // 第二处拆行＝第二套行语义，将来必分叉。
        assert_eq!(
            body.matches("split('\\n')").count(),
            1,
            "拆行只许写在 text_lines 一处，别处再 split 就是第二套"
        );
    }

    /// REQ-006：多行文字的墨必须**真的延伸到最后一行**——行高算术错就会削掉末行，
    /// 那是"确认之后图上少一行"的成因（裁图按选区走，层里少一行就永久少一行）。
    #[test]
    fn multiline_ink_reaches_the_last_row_and_empty_list_stays_transparent() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::new(140, 160);
        let fs = 20.0;
        let obj = AnnoObject {
            shape: Shape::Text {
                at: (6.0, 6.0),
                text: "甲\n乙\n丙\n丁".into(),
                font_size: fs,
                color: RED,
            },
            erased: vec![],
        };
        let layer = render(&[obj], &bg, &m);
        let line_h = m.line_height(fs);
        // 四行：最后一行的那一档必须有墨
        let y0 = (6.0 + 3.0 * line_h + 2.0) as u32;
        let y1 = (6.0 + 4.0 * line_h - 2.0).min(160.0 - 1.0) as u32;
        let inked = (y0..=y1).any(|y| (8u32..130u32).any(|x| layer.get_pixel(x, y)[3] > 0));
        assert!(inked, "末行（第四行）必须有墨，否则裁出去就少一行");
        // 空列表仍然全透明：没画标注时不许有任何变化（REQ-006 的"与现状逐像素同"）
        let none = render(&[], &bg, &m);
        assert!(none.pixels().all(|p| p[3] == 0), "空对象列表必须全透明");
    }

    /// 把「有墨必在盒内」这条判据（`text_hit_box_covers_every_inked_row`）推广到二维、推广到
    /// **七件落墨形状的有墨像素一个不许掉在 `ink_box` 外**。抓的是"几何比墨窄"这一族，把外扩取零
    /// 逐件跑一遍量过：涂一条 y=100 的水平马赛克（块度 24）墨占
    /// x 24..215 · y 96..119，而纯几何盒是 x 30..200 · y 100..100，**4089 个有墨像素在盒外**；
    /// 箭头的翼占 y 42..77，盒是 y 60..60。选中框画几何盒＝一根压在带子正中的细线，看着像没选中；
    /// 矩形橡皮（REQ-005 那一半）框在带子上却没碰到中线也会漏。
    /// 文字那一格是后补的：它以前横向按 0.6 平估，`MMMMWWWW` 字号 20 有 53 像素的墨落在盒右之外，
    /// 当时只能"只核纵向"；横向换成落墨那支字体的真实推进之后，这一族的判据对七件一视同仁。
    #[test]
    fn ink_box_contains_every_inked_pixel() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::from_fn(240, 200, |x, y| {
            image::Rgba([(x % 251) as u8, (y % 241) as u8, 90, 255])
        });
        let cases = [
            (
                "框",
                Shape::Rect {
                    a: (30.0, 30.0),
                    b: (150.0, 90.0),
                    width: 7.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
            ),
            (
                "直线",
                Shape::Line {
                    a: (20.0, 120.0),
                    b: (200.0, 124.0),
                    width: 7.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
            ),
            (
                "箭头",
                Shape::Arrow {
                    from: (30.0, 60.0),
                    to: (180.0, 60.0),
                    width: 7.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
            ),
            (
                "铅笔",
                Shape::Pencil {
                    points: vec![(40.0, 160.0), (120.0, 150.0), (190.0, 170.0)],
                    width: 7.0,
                    color: RED,
                    style: LineStyle::Solid,
                },
            ),
            (
                "序号",
                Shape::Serial {
                    center: (60.0, 100.0),
                    radius: 14.0,
                    number: 12,
                    color: RED,
                },
            ),
            (
                "马赛克",
                Shape::Mosaic {
                    points: vec![(30.0, 100.0), (200.0, 100.0)],
                    width: 4.0,
                    block: 24,
                },
            ),
            (
                "文字",
                Shape::Text {
                    at: (16.0, 40.0),
                    text: "字宽MMMMWg".into(),
                    font_size: 20.0,
                    color: RED,
                },
            ),
        ];
        for (name, shape) in cases {
            let obj = AnnoObject {
                shape,
                erased: vec![],
            };
            let layer = render(std::slice::from_ref(&obj), &bg, &m);
            let (x0, y0, x1, y1) = obj.ink_box();
            let mut outside: Vec<(u32, u32)> = Vec::new();
            for y in 0..200u32 {
                for x in 0..240u32 {
                    if layer.get_pixel(x, y)[3] == 0 {
                        continue;
                    }
                    if (x as f32) < x0 - 1.0
                        || (x as f32) > x1 + 1.0
                        || (y as f32) < y0 - 1.0
                        || (y as f32) > y1 + 1.0
                    {
                        outside.push((x, y));
                    }
                }
            }
            assert!(
                outside.is_empty(),
                "{name}：{} 个有墨像素掉在落墨盒外（盒 x {x0}..{x1} · y {y0}..{y1}），第一个在 {:?}",
                outside.len(),
                outside.first()
            );
        }
    }

    /// 上一条只管"墨别出盒"，管不住盒子**松**。按"半宽＋一整格"外扩那种写法量出来是
    /// 盒 y 74..126 对实测墨 y 96..119——上下各松出一格多，一条 24 像素高的带子套进 52 像素的框。
    /// 这一条钉住贴边，分两个方向要：
    /// - **垂直于笔迹**那一侧（带子的厚度方向）必须停在真正被涂到的那圈格边界上，容 1 像素；
    /// - **沿笔迹**那一侧可以松到一格：方块按整幅网格切，笔迹两端的圆头半径 `reach` 够不到角上那格时，
    ///   那一格不上墨，而 AABB 推不出这种角（量到：粗细 14·块度 24 横涂，盒 x 0..216 对墨 24..215）。
    #[test]
    fn mosaic_ink_box_hugs_the_band_it_paints() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::from_fn(240, 200, |x, y| {
            image::Rgba([(x % 251) as u8, (y % 241) as u8, 90, 255])
        });
        for (width, block) in [(4.0f32, 24u32), (8.0, 24), (14.0, 24), (7.0, 37), (4.0, 8)] {
            for horizontal in [true, false] {
                let pts = if horizontal {
                    [(30.0, 100.0), (200.0, 100.0)]
                } else {
                    [(100.0, 30.0), (100.0, 200.0)]
                };
                let obj = AnnoObject {
                    shape: Shape::Mosaic {
                        points: pts.to_vec(),
                        width,
                        block,
                    },
                    erased: vec![],
                };
                let layer = render(std::slice::from_ref(&obj), &bg, &m);
                let mut ink: Option<(f32, f32, f32, f32)> = None;
                for y in 0..200u32 {
                    for x in 0..240u32 {
                        if layer.get_pixel(x, y)[3] == 0 {
                            continue;
                        }
                        let (fx, fy) = (x as f32, y as f32);
                        ink = match ink {
                            None => Some((fx, fy, fx, fy)),
                            Some((a, b, c, d)) => {
                                Some((a.min(fx), b.min(fy), c.max(fx), d.max(fy)))
                            }
                        };
                    }
                }
                let (ix0, iy0, ix1, iy1) = ink.expect("这一档马赛克一个字都没落，样本失效");
                let (x0, y0, x1, y1) = obj.ink_box();
                let (cb0, cb1, ci0, ci1) = if horizontal {
                    (y0, y1, iy0, iy1)
                } else {
                    (x0, x1, ix0, ix1)
                };
                let (ab0, ab1, ai0, ai1) = if horizontal {
                    (x0, x1, ix0, ix1)
                } else {
                    (y0, y1, iy0, iy1)
                };
                let dir = if horizontal { "横涂" } else { "竖涂" };
                assert!(
                    cb0 >= ci0 - 1.0 && cb1 <= ci1 + 2.0,
                    "粗细 {width}·块度 {block} {dir}：带子厚度方向没贴住格边——盒 {cb0}..{cb1} 对墨 {ci0}..{ci1}"
                );
                assert!(
                    ab0 >= ai0 - block as f32 - 1.0 && ab1 <= ai1 + block as f32 + 2.0,
                    "粗细 {width}·块度 {block} {dir}：沿笔方向超出了一格——盒 {ab0}..{ab1} 对墨 {ai0}..{ai1}"
                );
            }
        }
    }

    /// 箭头由三段圆头线段组成（杆 + 两条 [`arrow_head`] 斜线），落墨的最外沿只可能在**四个端点
    /// 外半笔宽**处，所以盒子必须跟着翼点走。213 那版图省事按"几何盒四周外扩半根头长"，
    /// 只够住翼尖的垂直分量：**杆比头短**时斜向的翼尖会从起笔那头探出盒子（量过：粗细 7·
    /// 杆长 10·45°，盒 x 102.5..144.6 · y 82.5..124.6 对实测墨 x 96..130 · y 76..110，
    /// **84 个有墨像素在盒外**）——选中框把箭头两个角削掉，看着像没框住。反方向它又太松：
    /// 粗细 7·杆长 60 的横箭头墨到 x 183，盒却画到 197.5，尖端前方白留半根头长。
    /// 这条两头都钉住：一个像素不许掉出去，盒子也不许多过墨两像素以上。
    #[test]
    fn arrow_ink_box_follows_the_head_it_paints() {
        let Ok(m) = FileMetrics::open() else { return };
        let bg = RgbaImage::from_fn(320, 320, |x, y| {
            image::Rgba([(x % 251) as u8, (y % 241) as u8, 90, 255])
        });
        for width in [2.0f32, 4.0, 7.0, 14.0] {
            for deg in [0, 45, 90, 135, 180, 270] {
                for len in [8.0f32, 10.0, 20.0, 60.0] {
                    let from = (160.0, 160.0);
                    let rad = (deg as f32).to_radians();
                    let to = (from.0 + len * rad.cos(), from.1 + len * rad.sin());
                    let obj = AnnoObject {
                        shape: Shape::Arrow {
                            from,
                            to,
                            width,
                            color: RED,
                            style: LineStyle::Solid,
                        },
                        erased: vec![],
                    };
                    let layer = render(std::slice::from_ref(&obj), &bg, &m);
                    let mut ix0 = f32::INFINITY;
                    let mut iy0 = f32::INFINITY;
                    let mut ix1 = f32::NEG_INFINITY;
                    let mut iy1 = f32::NEG_INFINITY;
                    for (x, y, px) in layer.enumerate_pixels() {
                        if px[3] > 0 {
                            ix0 = ix0.min(x as f32);
                            iy0 = iy0.min(y as f32);
                            ix1 = ix1.max(x as f32);
                            iy1 = iy1.max(y as f32);
                        }
                    }
                    assert!(
                        ix1 >= ix0,
                        "粗细 {width}·杆长 {len}·{deg}°：样本自己就没墨，这条什么也没锁"
                    );
                    let (bx0, by0, bx1, by1) = obj.ink_box();
                    let outside = layer
                        .enumerate_pixels()
                        .filter(|(x, y, px)| {
                            let (fx, fy) = (*x as f32, *y as f32);
                            px[3] > 0
                                && (fx < bx0 - 1.0
                                    || fx > bx1 + 1.0
                                    || fy < by0 - 1.0
                                    || fy > by1 + 1.0)
                        })
                        .count();
                    let both = format!(
                        "粗细 {width}·杆长 {len}·{deg}°：盒 x {bx0:.1}..{bx1:.1} y {by0:.1}..{by1:.1} 对墨 x {ix0:.0}..{ix1:.0} y {iy0:.0}..{iy1:.0}"
                    );
                    assert_eq!(outside, 0, "{both} → {outside} 个有墨像素掉在落墨盒外");
                    assert!(
                        bx0 >= ix0 - 2.0
                            && by0 >= iy0 - 2.0
                            && bx1 <= ix1 + 2.0
                            && by1 <= iy1 + 2.0,
                        "{both} → 盒子比实际落墨松出一截"
                    );
                }
            }
        }
    }
}
