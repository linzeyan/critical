use crate::Design;
use crate::demolition::{self, Charge, Plan, Spot, Stack};

pub fn money(v: f64) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}${out}", if n < 0 { "-" } else { "" })
}

pub fn ratio_text(ratio: f64) -> String {
    if ratio.is_finite() {
        format!("{ratio:.2}")
    } else {
        "挫屈".to_string()
    }
}

pub fn star_text(stars: u8) -> String {
    (0..3).map(|i| if i < stars { '★' } else { '☆' }).collect()
}

pub fn charge_name(c: Charge) -> &'static str {
    match c {
        Charge::Small => "小號",
        Charge::Medium => "中號",
        Charge::Large => "大號",
    }
}

fn charge_mark(c: Charge) -> &'static str {
    match c {
        Charge::Small => "小",
        Charge::Medium => "中",
        Charge::Large => "大",
    }
}

pub fn mm(v: f64) -> String {
    let s = format!("{:.2}", v * 1000.0);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn limit_text(c: Charge) -> String {
    format!("切深 {} mm，{} m 外減到零", mm(c.depth()), c.radius())
}

pub fn stack_text(stack: &Stack) -> String {
    let parts: Vec<String> = Charge::ALL
        .iter()
        .filter(|&&c| stack.count(c) > 0)
        .map(|&c| match stack.count(c) {
            1 => charge_mark(c).to_string(),
            n => format!("{}×{n}", charge_mark(c)),
        })
        .collect();
    parts.join(" ")
}

pub fn plan_text(plan: &Plan) -> String {
    format!(
        "{} 處 {} 顆，共 {} 點",
        plan.len(),
        demolition::charges(plan),
        demolition::points(plan)
    )
}

pub fn tally_text(cut: usize, weak: usize) -> String {
    match (cut, weak) {
        (0, w) => format!("削弱 {w} 根，還沒切斷"),
        (c, 0) => format!("切斷 {c} 根"),
        (c, w) => format!("切斷 {c} 根，削弱 {w} 根"),
    }
}

pub fn spot_title(design: &Design, spot: Spot) -> String {
    match spot {
        Spot::Joint(j) => format!("節點，{} 根桿件交會", design.joint_degree(j)),
        Spot::Along { member, step } => format!(
            "#{} 桿件上，離端點 {:.2} m",
            member + 1,
            step as f64 * demolition::SNAP
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(0.0), "$0");
        assert_eq!(money(999.4), "$999");
        assert_eq!(money(1234567.0), "$1,234,567");
        assert_eq!(money(-1000.0), "-$1,000");
    }

    #[test]
    fn star_text_has_three_slots() {
        assert_eq!(star_text(0), "☆☆☆");
        assert_eq!(star_text(2), "★★☆");
    }

    #[test]
    fn a_member_past_its_buckling_load_says_so_instead_of_infinity() {
        assert_eq!(ratio_text(0.984), "0.98");
        assert_eq!(ratio_text(f64::INFINITY), "挫屈");
    }
}
