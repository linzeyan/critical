use crate::analysis::{FACTOR_LL, IMPACT, MemberResult};
use crate::demolition::FALL_DROP;
use crate::session::{Session, Target};
use crate::text::{money, plan_text};
use crate::truck::TRUCK_SPEED;
use crate::{FixedKind, Outcome, Stability, Stock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Pass,
    Fail,
    Miss,
    Plain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Cost,
    Points,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub title: String,
    pub tone: Tone,
    pub stars: Option<u8>,
    pub score: Option<(Score, String)>,
    pub detail: String,
    pub primary: &'static str,
    pub secondary: &'static str,
}

pub fn test_card(s: &Session) -> Option<Card> {
    let t = s.test.as_ref()?;
    if !t.finished {
        return None;
    }
    let failed = t.failed_members();
    if !t.collapsing && t.analysis.passed() {
        let stars = s.site.stars(t.cost.total, true);
        let next = match stars {
            1 => format!("壓到 {} 以下可以拿到兩顆星", money(s.site.reference_cost)),
            2 => format!("壓到 {} 以下可以拿到三顆星", money(s.site.challenge_cost)),
            _ => "滿分。換一個場地挑戰看看".to_string(),
        };
        return Some(Card {
            title: "卡車安全通過".to_string(),
            tone: Tone::Pass,
            stars: Some(stars),
            score: Some((Score::Cost, format!("造價 {}", money(t.cost.total)))),
            detail: next,
            primary: "回到設計",
            secondary: "再看一次",
        });
    }
    let (title, tone, detail) = match t.sim.first_break() {
        _ if !t.analysis.is_stable() => (
            "橋在自己的重量下垮了".to_string(),
            Tone::Fail,
            "結構不穩定：回到設計看紅色虛線，補上斜桿。".to_string(),
        ),
        None => (
            "橋沒垮，但不合規範".to_string(),
            Tone::Miss,
            format!(
                "這次最吃力的桿件用到 {:.0}% 的強度，沒有斷。\n規範要留安全餘裕，拿 {:.1} 倍重的卡車檢查：有 {} 根桿件超過容許值，回到設計時會幫你選好。",
                t.sim.peak_ratio() * 100.0,
                FACTOR_LL * IMPACT,
                failed.len(),
            ),
        ),
        Some(at) => {
            let place = if at == 0.0 {
                "卡車還沒上橋".to_string()
            } else {
                format!("卡車開到 {:.1} m 時", t.broke_at().unwrap_or(t.front))
            };
            let names: Vec<String> = failed
                .iter()
                .take(4)
                .map(|m| format!("#{}", m + 1))
                .collect();
            let held = t.sim.outcome() == Outcome::Survived;
            let (title, rest) = if held {
                (
                    format!("{place}，有桿件斷了"),
                    "其他桿件撐住了，橋沒有垮，但測試不算通過。",
                )
            } else if at == 0.0 {
                (format!("{place}，橋就撐不住自己的重量"), "")
            } else {
                (format!("{place}，橋垮了"), "")
            };
            (
                title,
                Tone::Fail,
                format!(
                    "先斷的桿件：{}。{rest}\n點桿件看它的挫屈曲線和影響線。",
                    names.join("、")
                ),
            )
        }
    };
    Some(Card {
        title,
        tone,
        stars: None,
        score: None,
        detail,
        primary: "回到設計",
        secondary: "再看一次",
    })
}

pub fn test_note() -> String {
    format!(
        "粗細、深淺、數字和 ✕ 看規範：卡車放大 {:.1} 倍。變形和斷裂看實際：同一輛卡車不放大，時速 {:.0} 公里開過，在橋中央煞一次車。",
        FACTOR_LL * IMPACT,
        TRUCK_SPEED * 3.6,
    )
}

pub fn blast_card(s: &Session) -> Option<Card> {
    let d = s.demolition.as_ref()?;
    let b = d.blast.as_ref()?;
    let v = b.verdict.as_ref()?;
    let (title, tone, stars, score, detail) = match d.level {
        Some(level) if v.achieved => {
            let stars = level.stars(b.points, true);
            let next = match stars {
                3 => "最少點數。換一個場地挑戰看看".to_string(),
                2 => format!("壓到 {} 點以下可以拿到三顆星", level.par),
                _ => format!("壓到 {} 點以下可以拿到兩顆星", level.good),
            };
            (
                "目標達成".to_string(),
                Tone::Pass,
                Some(stars),
                Some((Score::Points, format!("用了 {} 點炸藥", b.points))),
                next,
            )
        }
        Some(_) => {
            let (stayed, extra) = v.misses(&d.goal);
            let mut lines = Vec::new();
            if v.fallen() == 0 && extra == 0 {
                lines.push("剩下的桿件還撐得住，橋沒有倒。試試切斷別的桿件。".to_string());
            } else {
                if stayed > 0 {
                    lines.push(format!("還有 {stayed} 格該掉的橋面沒掉下去。"));
                }
                if extra > 0 {
                    lines.push(format!("多垮了 {extra} 格該留著的橋面。"));
                }
            }
            (
                "沒有達成目標".to_string(),
                Tone::Miss,
                None,
                None,
                lines.join("\n"),
            )
        }
        None => (
            format!("橋面掉了 {} / {} 格", v.fallen(), v.drops.len()),
            Tone::Plain,
            None,
            None,
            format!("用了 {} 點炸藥。沙盒不計分。", b.points),
        ),
    };
    Some(Card {
        title,
        tone,
        stars,
        score,
        detail,
        primary: "重新放炸藥",
        secondary: "清除炸藥",
    })
}

pub fn status_verdict(s: &Session) -> (&'static str, Tone) {
    match &s.analysis.stability {
        Stability::Unstable { .. } => ("▲ 結構不穩定", Tone::Fail),
        Stability::Stable if s.analysis.passed() => ("✓ 結構穩定，撐得住", Tone::Pass),
        Stability::Stable => ("✕ 結構穩定，但有桿件超過規範", Tone::Fail),
    }
}

pub struct Check {
    pub headline: String,
    pub tone: Tone,
    pub detail: Option<String>,
}

pub fn structure_check(s: &Session) -> Check {
    let a = &s.analysis;
    match &a.stability {
        Stability::Unstable { loose, .. } => Check {
            headline: "▲ 不穩定".to_string(),
            tone: Tone::Fail,
            detail: Some(if s.design.members.is_empty() {
                "還沒有桿件。從一端的橋台開始，用三角形把橋面節點撐起來。".to_string()
            } else {
                format!(
                    "有 {} 個節點可以自由移動（畫布上的紅色虛線）。每一格都要是三角形，或加一根斜桿。桿件數＋支承反力數至少要等於節點數 × 2。",
                    loose.len()
                )
            }),
        },
        Stability::Stable if a.passed() => Check {
            headline: "✓ 撐得住".to_string(),
            tone: Tone::Pass,
            detail: None,
        },
        Stability::Stable => Check {
            headline: format!("✕ {} 根桿件超過規範容許值", a.overloaded().len()),
            tone: Tone::Fail,
            detail: None,
        },
    }
}

pub fn member_advice(r: &MemberResult, stock: Stock) -> &'static str {
    let tension_governs =
        r.max_tension / r.tension_capacity >= r.max_compression / r.compression_capacity;
    let bending_governs = r.max_moment / r.moment_capacity
        >= (r.max_tension / r.tension_capacity).max(r.max_compression / r.compression_capacity);
    if r.ratio <= 1.0 {
        if r.ratio < 0.4 {
            "還有很多餘裕，可以試試更小的斷面省錢。"
        } else {
            "受力在容許範圍內。"
        }
    } else if bending_governs {
        "彎矩太大：節點是剛接的，桿件會跟著彎。加大斷面，或加斜桿讓力改走軸向。"
    } else if tension_governs {
        "拉力超過容許值：加大斷面或改用更強的鋼。"
    } else if stock.slenderness_lambda(r.length) > 2.25 {
        "壓力下會挫屈：桿件太細長。加大斷面（方管的 r 比較大）或把它縮短。"
    } else {
        "壓力超過容許值：加大斷面或改用更強的鋼。"
    }
}

pub fn joint_title(kind: Option<FixedKind>) -> &'static str {
    match kind {
        Some(FixedKind::Deck) => "橋面節點",
        Some(FixedKind::Abutment) => "橋台支承",
        Some(FixedKind::Pier) => "橋墩支承",
        Some(FixedKind::ArchAbutment) => "拱座",
        Some(FixedKind::Anchorage) => "錨點",
        None => "節點",
    }
}

pub fn target_note(target: Target) -> &'static str {
    match target {
        Target::Level => {
            "這個場地的爆破關卡橋：每格都有交叉斜桿，單獨一顆小號炸不垮。達成目標就記成績，用的點數越少星越多。"
        }
        Target::Sandbox => "你畫的設計，複製一份來炸，不會改到原本的設計，也不計分。",
    }
}

pub fn goal_text(s: &Session) -> Option<(String, String, String)> {
    let d = s.demolition.as_ref()?;
    let (title, detail) = match d.target {
        Target::Level => (d.goal.title(&s.site).to_string(), d.goal.detail(&s.site)),
        Target::Sandbox => (
            "沙盒".to_string(),
            "看看要炸哪幾根，整段橋面才會掉進河谷。".to_string(),
        ),
    };
    let rule =
        format!("橋面中點比原本低 {FALL_DROP:.0} m 以上算掉下去；留在原位的要低不到 0.3 m。");
    Some((title, detail, rule))
}

pub const HOW_TO_DEMOLISH: [&str; 3] = [
    "選炸藥大小，點桿件上任何位置或節點放下去。點已放的炸藥可以調整那裡放幾顆，右鍵拿掉一顆。",
    "炸藥像切割索一樣繞桿件一圈，從四面同時切進去，離炸點越遠切得越淺，疊放的切深相加：方管切過管壁、實心棒切到中心就斷開，沒切斷就只剩缺口內的斷面受力。放在節點上，交會的桿件都會切到。",
    "切斷之後，橋照實際的重量和強度動起來：剩下的桿件撐不住就跟著斷，一路垮下去。",
];

pub fn blast_state(s: &Session) -> Option<(String, &'static str)> {
    let d = s.demolition.as_ref()?;
    let state = match &d.blast {
        None if d.plan.is_empty() => "還沒放炸藥".to_string(),
        None => format!("炸藥 {}", plan_text(&d.plan)),
        Some(b) if b.verdict.is_none() => "引爆中…".to_string(),
        Some(b) => format!("引爆完成，用了 {} 點", b.points),
    };
    let hint = if d.armed() {
        "點桿件或節點放炸藥　右鍵拿掉　[ ] 換大小　Esc 回到設計"
    } else {
        "R 重新放炸藥　Esc 回到設計"
    };
    Some((state, hint))
}

pub fn star_hint(s: &Session) -> String {
    format!(
        "★ 通過載重測試\n★★ 造價 ≤ {}\n★★★ 造價 ≤ {}",
        money(s.site.reference_cost),
        money(s.site.challenge_cost)
    )
}

pub const ABOUT: &str = "2D 桁架橋設計與載重測試。桿件檢查採 AASHTO LRFD：節點剛接，軸力與彎矩合併（拉力 φ=0.95、壓力 φ=0.90、彎矩 φ=1.00），載重為 HL-93 設計卡車加 33% 衝擊，再乘 1.75。變形、斷裂與崩塌是動力學模擬：同一輛卡車不放大，時速 30 公里開過，在橋中央煞一次車，含懸吊的彈跳。造價是遊戲用的數字。";
pub const SPONSOR: &str = "贊助開發";
pub const SPONSOR_URL: &str = "https://linzeyan.github.io/zh-tw/support/";
pub const FONT_CREDIT: &str = "字型：Noto Sans TC、JetBrains Mono（SIL Open Font License）";
pub const STORE_FULL: &str =
    "存檔空間滿了，沒有儲存。按取消，到「檔案」選單刪掉幾份不用的存檔再存一次。";
pub const IMPORT_NOTE: &str = "貼上別人給你的連結；會取代目前場地的設計，可以用復原找回。";

pub fn share_text(kind: crate::session::Shared) -> (&'static str, &'static str, &'static str) {
    match kind {
        crate::session::Shared::Link => (
            "分享連結已複製",
            "打開這個連結就會載入同一座橋。設計整個存在連結裡，不會上傳到任何伺服器。",
            "分享連結",
        ),
        crate::session::Shared::Code => (
            "設計代碼已複製",
            "這段 JSON 就是整座橋。貼到「匯入分享連結或代碼」就能載入，也可以存成文字檔自己保管。",
            "設計代碼",
        ),
    }
}
