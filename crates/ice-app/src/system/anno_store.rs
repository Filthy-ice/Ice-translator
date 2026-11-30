//! 标注侧车：一张历史截图配一对「未烧录底图 + 对象列表」，让重启后还能接着编辑。
//!
//! 历史目录里那张 PNG 是**烧录后**的成品（墨水已经压进像素）。而"钉住之后还能接着改"
//! （CHG-016 REQ-005/006）要求成品旁边留一份可编辑的真相：对象列表（能选中、能改样式、
//! 能擦）加一张没落过墨的底图。两者放进历史目录下的 `anno/` 子目录，用历史 PNG 的
//! 文件名主干一一对应。
//!
//! 两条纪律长在这个模块里：
//! - **成对**：底图与 JSON 要么都在、要么整体按"没有侧车"处理。只找到一侧也当读不出，
//!   退回只显烧录图的老路（REQ-009）——不许拿一份配不上的底图去还原用户的标注。
//! - **不挡路**：`anno/` 是目录，[`super::capture::list`] 只认文件。少了那道过滤，侧车会
//!   混进 F2 队列与老化里——子目录攒孤儿文件只是浪费磁盘，混进历史列表是错行为。

use std::io::Write;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::state::Anno;
use crate::system::annotate::ObjectList;

/// 侧车所在子目录（历史目录下面那一格）。
const SUBDIR: &str = "anno";
/// 侧车格式版本。字段形状一变就加一：版本不符读不出来，按不可编辑退回，不做兼容转换。
const SCHEMA_VERSION: u32 = 1;
/// 原子替换的中转后缀：先写 `.tmp` 再改名，中途崩掉只留一个没人读的名字。
const TMP_SUFFIX: &str = ".tmp";

/// 落盘的形状：版本号 + 对象列表摊平。撤销栈不在里面（它是这一轮的编辑史）。
#[derive(Serialize, Deserialize)]
struct Sidecar {
    schema_version: u32,
    #[serde(flatten)]
    list: ObjectList,
}

/// 某张历史截图对应的侧车两份路径（JSON + 底图）。不要求目录已存在：写的一侧自己建。
fn pair(shots_dir: &Path, shot: &Path) -> Option<(PathBuf, PathBuf)> {
    let stem = shot.file_stem().and_then(|s| s.to_str())?;
    let dir = shots_dir.join(SUBDIR);
    Some((
        dir.join(format!("{stem}.json")),
        dir.join(format!("{stem}.base.png")),
    ))
}

/// 同目录中转名（同盘才能 rename）。
fn tmp_path(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("anno");
    path.with_file_name(format!("{name}{TMP_SUFFIX}"))
}

/// 先落临时名再改名替换。失败扫掉临时件，不留第二个名字。
fn rename_into(tmp: &Path, path: &Path) -> std::io::Result<()> {
    let result = std::fs::rename(tmp, path);
    if result.is_err() {
        std::fs::remove_file(tmp).ok();
    }
    result
}

/// 存侧车：未烧录底图 PNG + 对象列表 JSON，两份都写成才算成功。
///
/// 返回是否写成，**调用方不因失败而退回**：成品 PNG 已经落盘，侧车少一份只是这张
/// 以后不能再编辑——比"整张图没存"轻得多。日志只带 io/serde 自身的消息，不带路径
/// （那个目录名本身就是用户位置信息）。
pub fn save_sidecar(shots_dir: &Path, shot: &Path, anno: &Anno) -> bool {
    let Some((json, base)) = pair(shots_dir, shot) else {
        return false;
    };
    let payload = match serde_json::to_vec(&Sidecar {
        schema_version: SCHEMA_VERSION,
        list: anno.objects.clone(),
    }) {
        Ok(bytes) => bytes,
        Err(e) => {
            tracing::warn!("标注侧车序列化失败：{e}");
            return false;
        }
    };
    if save_png(&base, &anno.base).is_err() {
        tracing::warn!("标注侧车的底图落不出去");
        return false;
    }
    if write_bytes(&json, &payload).is_err() {
        // 只写成底图就是半对：宁可全没，也不能让 load 读到配不上的底图
        std::fs::remove_file(&base).ok();
        return false;
    }
    true
}

fn save_png(path: &Path, pixels: &RgbaImage) -> std::io::Result<()> {
    let tmp = tmp_path(path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    pixels
        .save_with_format(&tmp, image::ImageFormat::Png)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    rename_into(&tmp, path)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = tmp_path(path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = std::fs::File::create(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| file.flush());
    drop(file);
    if let Err(e) = result {
        std::fs::remove_file(&tmp).ok();
        return Err(e);
    }
    rename_into(&tmp, path)
}

/// 读出侧车，重建可编辑的那份标注。缺文件、坏 JSON、版本不符、底图读不出——一律 `None`，
/// 调用方退回 REQ-009 那条"只有烧录图"的路。不区分哪一档失败：对用户是同一句话。
pub fn load_sidecar(shots_dir: &Path, shot: &Path) -> Option<Anno> {
    let (json, base) = pair(shots_dir, shot)?;
    let Ok(text) = std::fs::read_to_string(&json) else {
        return None;
    };
    let Ok(sidecar) = serde_json::from_str::<Sidecar>(&text) else {
        tracing::debug!("标注侧车读不成：JSON 不合法或字段不符");
        return None;
    };
    if sidecar.schema_version != SCHEMA_VERSION {
        tracing::debug!("标注侧车版本不符，按不可编辑处理");
        return None;
    }
    let Ok(picture) = image::open(&base) else {
        tracing::debug!("标注侧车的底图读不出来");
        return None;
    };
    Some(Anno {
        base: picture.to_rgba8(),
        objects: sidecar.list,
    })
}

/// 老化删 PNG 时把侧车对一起删掉（REQ-006「不留孤儿」）。没标注的绝大多数历史走这条路
/// 时两个文件都不存在，不该产生任何盘上动作与日志。
pub fn remove_sidecar(shots_dir: &Path, shot: &Path) {
    let Some((json, base)) = pair(shots_dir, shot) else {
        return;
    };
    let json_gone = std::fs::remove_file(&json).is_ok();
    let base_gone = std::fs::remove_file(&base).is_ok();
    if json_gone || base_gone {
        tracing::debug!("标注侧车随截图删掉");
    }
}

/// 「清除所有历史」连侧车一起清（REQ-006「补清子目录」）：整个 `anno/` 删掉，
/// 返回是否干净（目录本来不存在也算干净）。
pub fn clear_sidecars(shots_dir: &Path) -> bool {
    let dir = shots_dir.join(SUBDIR);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => {
            tracing::warn!("标注侧车没清干净");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::annotate::{AnnoObject, EraseStamp, LineStyle, ObjectList, Shape};

    const STEM: &str = "shot-4242-1700000000-7";

    /// 造一张够格的标注：矩形（虚线）+ 被擦过半的箭头 + 序号标，带三条撤销历史。
    fn sample_anno() -> Anno {
        let mut list = ObjectList::new();
        list.push(AnnoObject {
            shape: Shape::Rect {
                a: (4.0, 6.0),
                b: (64.0, 40.0),
                width: 4.0,
                color: [220, 40, 40, 255],
                style: LineStyle::Dashed,
            },
            erased: vec![],
        });
        list.push(AnnoObject {
            shape: Shape::Arrow {
                from: (10.0, 50.0),
                to: (58.0, 20.0),
                width: 3.0,
                color: [30, 120, 220, 255],
                style: LineStyle::Solid,
            },
            erased: vec![EraseStamp::Pen {
                points: vec![(20.0, 40.0), (26.0, 36.0)],
                width: 9.0,
            }],
        });
        list.push_serial((48.0, 12.0), 14.0, [220, 40, 40, 255]);
        Anno {
            // 底图逐点不同色：整幅同色的话，"往返逐像素相等"会放过行序错乱这类读错
            base: RgbaImage::from_fn(32, 24, |x, y| image::Rgba([x as u8, y as u8, 40, 255])),
            objects: list,
        }
    }

    /// 历史目录里那张 PNG（侧车按它的文件主干配对）。这里只要名字与文件在，内容不重要。
    fn shot(dir: &Path) -> PathBuf {
        shot_named(dir, STEM)
    }

    fn shot_named(dir: &Path, stem: &str) -> PathBuf {
        let path = dir.join(format!("{stem}.png"));
        std::fs::File::create(&path).unwrap();
        path
    }

    /// REQ-006 主断言：存进去再读出来，底图逐像素相等、对象列表逐字段相等。
    #[test]
    fn a_saved_sidecar_loads_back_identical() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        let anno = sample_anno();

        assert!(save_sidecar(shots, &path, &anno));
        let back = load_sidecar(shots, &path).expect("刚存的侧车必须读得回来");

        assert_eq!(back.base.dimensions(), anno.base.dimensions());
        for (a, b) in back.base.pixels().zip(anno.base.pixels()) {
            assert_eq!(a.0, b.0);
        }
        assert_eq!(back.objects.objects, anno.objects.objects);
        assert_eq!(back.objects.revision, anno.objects.revision);
        assert_eq!(back.objects.next_serial, anno.objects.next_serial);
    }

    /// 撤销栈不落盘：重启后"撤销到上一轮"不存在，读回来的列表该从头可撤。
    #[test]
    fn the_undo_stack_is_not_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        let anno = sample_anno();
        let mut probe = anno.clone();
        assert!(
            probe.objects.undo(),
            "样本自己要先有可撤历史，不然这条什么也没锁"
        );

        save_sidecar(shots, &path, &anno);
        let mut back = load_sidecar(shots, &path).unwrap();
        assert!(!back.objects.undo(), "撤销栈不许跟着侧车活过重启");
        assert_eq!(back.objects.objects, anno.objects.objects);
    }

    /// 坏 JSON 不许 panic，也不许还原出一半东西——`None` 让调用方退回只显烧录图。
    #[test]
    fn a_corrupt_sidecar_json_loads_as_none_instead_of_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        std::fs::create_dir_all(shots.join(SUBDIR)).unwrap();
        std::fs::write(
            shots.join(SUBDIR).join(format!("{STEM}.json")),
            b"{\"objects\": [",
        )
        .unwrap();
        assert!(load_sidecar(shots, &path).is_none());
    }

    /// 版本不符＝不可编辑：格式变了以后，旧文件不许被按新形状猜读。
    #[test]
    fn a_sidecar_from_another_schema_version_loads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        save_sidecar(shots, &path, &sample_anno());
        let json = shots.join(SUBDIR).join(format!("{STEM}.json"));
        let text = std::fs::read_to_string(&json).unwrap();
        let bumped = text.replace(
            &format!("\"schema_version\":{SCHEMA_VERSION}"),
            "\"schema_version\":999",
        );
        assert_ne!(bumped, text, "存出去的该带版本号");
        std::fs::write(&json, bumped).unwrap();
        assert!(load_sidecar(shots, &path).is_none());
    }

    /// 半对（有 JSON 没底图）按没有侧车处理：不许拿历史成品冒充未烧录底图。
    #[test]
    fn a_half_pair_loads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        save_sidecar(shots, &path, &sample_anno());
        std::fs::remove_file(shots.join(SUBDIR).join(format!("{STEM}.base.png"))).unwrap();
        assert!(load_sidecar(shots, &path).is_none());
    }

    /// 没标注过的截图：`load_sidecar` 安静返回 None，也不许在盘上建出目录。
    #[test]
    fn a_shot_without_sidecar_loads_as_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = shot(dir.path());
        assert!(load_sidecar(dir.path(), &path).is_none());
        assert!(
            !dir.path().join(SUBDIR).exists(),
            "只读的动作不该在盘上留东西"
        );
    }

    /// 重存同一张＝替换，盘上只留最新一对，也没有 .tmp 残留。
    #[test]
    fn saving_twice_replaces_the_pair_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        save_sidecar(shots, &path, &sample_anno());
        let mut second = sample_anno();
        second.objects.erase_rect((2.0, 2.0), (12.0, 12.0));
        save_sidecar(shots, &path, &second);

        let names: Vec<String> = std::fs::read_dir(shots.join(SUBDIR))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 2, "两份一套，重存不许攒旧版：{names:?}");
        assert!(
            names.iter().all(|name| !name.ends_with(TMP_SUFFIX)),
            "原子替换的中转名不该留下：{names:?}"
        );
        let back = load_sidecar(shots, &path).unwrap();
        assert_eq!(back.objects.objects, second.objects.objects);
        assert_eq!(back.base, second.base, "底图该是最新那份");
    }

    /// 老化删 PNG 时侧车对跟着走；本来没标注的再删一次不炸。
    #[test]
    fn deleting_a_shot_takes_its_sidecar_pair() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shot(shots);
        save_sidecar(shots, &path, &sample_anno());
        assert!(load_sidecar(shots, &path).is_some());

        remove_sidecar(shots, &path);
        assert!(load_sidecar(shots, &path).is_none());
        assert_eq!(std::fs::read_dir(shots.join(SUBDIR)).unwrap().count(), 0);
        remove_sidecar(shots, &path);
        remove_sidecar(shots, &shots.join("never-heard-of.png"));
    }

    /// 清空历史连侧车目录一起没，返回"干净"；没有侧车目录时也说干净。
    #[test]
    fn clearing_history_removes_the_whole_sidecar_dir() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        assert!(clear_sidecars(shots), "一次都没标过就该算清干净");
        for seq in 1..=3u64 {
            let path = shot_named(shots, &format!("shot-4242-170000000{seq}-1"));
            save_sidecar(shots, &path, &sample_anno());
        }
        assert_eq!(std::fs::read_dir(shots.join(SUBDIR)).unwrap().count(), 6);
        assert!(clear_sidecars(shots));
        assert!(!shots.join(SUBDIR).exists());
    }

    /// 走**清历史那一个入口**（`capture::clear_all`）验接线，不只是验 `clear_sidecars` 自己：
    /// 那张 PNG 被删了而侧车留在原地，用户就再也看不见它、也清不掉它——正是 REQ-006
    /// 「不留孤儿」要挡的那一格。
    #[test]
    fn clearing_history_through_the_capture_entry_point_also_empties_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        for seq in 1..=2u64 {
            let path = shot_named(shots, &format!("shot-4242-170000000{seq}-1"));
            save_sidecar(shots, &path, &sample_anno());
        }
        assert_eq!(crate::system::capture::clear_all(shots), 2);
        assert!(!shots.join(SUBDIR).exists(), "清了历史，侧车目录该跟着没");
        assert_eq!(crate::system::capture::list(shots).len(), 0);
    }

    /// 硬前置（REQ-006「SHALL NOT 被 list() 当成截图条目」）：侧车目录不许混进
    /// F2 队列与老化的输入——否则用户会"打开一个目录"，老化还会去删它。
    #[test]
    fn the_sidecar_dir_never_appears_as_a_shot() {
        let dir = tempfile::tempdir().unwrap();
        let shots = dir.path();
        let path = shots.join(format!("{STEM}.png"));
        image::RgbaImage::new(2, 2).save(&path).unwrap();
        save_sidecar(shots, &path, &sample_anno());

        let listed = crate::system::capture::list(shots);
        assert_eq!(listed.len(), 1, "只该认出那张 PNG：{listed:?}");
        assert_eq!(listed[0].path, path);
        let picked = crate::system::capture::next_unpinned(&listed, &[]).unwrap();
        assert_eq!(picked.path, path, "F2 选中的必须是那张 PNG 而不是侧车目录");
    }
}
