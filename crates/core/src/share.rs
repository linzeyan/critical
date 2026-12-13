use serde::{Deserialize, Serialize};

use crate::design::{Design, EditError, Member};
use crate::geom::Point;
use crate::material::{MaterialId, Section, Shape, Stock};
use crate::site::SiteId;

const VERSION: u32 = 1;
const LINK_KEY: &str = "d=";

#[derive(Serialize, Deserialize)]
struct File {
    v: u32,
    site: String,
    joints: Vec<[f64; 2]>,
    members: Vec<[u32; 5]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShareError {
    Encoding,
    Format,
    Version(u32),
    UnknownSite(String),
    BadStock,
    Invalid(EditError),
}

impl ShareError {
    pub fn message(&self) -> String {
        match self {
            ShareError::Encoding => "代碼不完整或不是本遊戲的分享連結".into(),
            ShareError::Format => "設計資料格式錯誤".into(),
            ShareError::Version(v) => format!("這份設計來自較新的版本（格式 v{v}）"),
            ShareError::UnknownSite(s) => format!("找不到場地「{s}」"),
            ShareError::BadStock => "設計裡有不存在的材料或斷面".into(),
            ShareError::Invalid(e) => format!("設計不合法：{}", e.message()),
        }
    }
}

pub fn to_json(design: &Design) -> String {
    let fixed = design.fixed_count();
    let file = File {
        v: VERSION,
        site: design.site.key().to_string(),
        joints: design.joints[fixed..].iter().map(|p| [p.x, p.y]).collect(),
        members: design
            .members
            .iter()
            .map(|m| {
                [
                    m.a as u32,
                    m.b as u32,
                    m.stock.material.code() as u32,
                    m.stock.section.shape.code() as u32,
                    m.stock.section.size_mm as u32,
                ]
            })
            .collect(),
    };
    serde_json::to_string(&file).expect("plain data serializes")
}

pub fn from_json(text: &str) -> Result<Design, ShareError> {
    let file: File = serde_json::from_str(text).map_err(|_| ShareError::Format)?;
    if file.v > VERSION {
        return Err(ShareError::Version(file.v));
    }
    let site_id = SiteId::from_key(&file.site).ok_or(ShareError::UnknownSite(file.site))?;
    let site = site_id.site();
    let joints = file
        .joints
        .iter()
        .map(|[x, y]| Point::new(*x, *y))
        .collect();
    let members = file
        .members
        .iter()
        .map(|&[a, b, mat, shape, size]| {
            let material = MaterialId::from_code(mat as u8).ok_or(ShareError::BadStock)?;
            let shape = Shape::from_code(shape as u8).ok_or(ShareError::BadStock)?;
            let size = u16::try_from(size).map_err(|_| ShareError::BadStock)?;
            let section = Section::new(shape, size).ok_or(ShareError::BadStock)?;
            Ok(Member {
                a: a as usize,
                b: b as usize,
                stock: Stock { material, section },
            })
        })
        .collect::<Result<Vec<_>, ShareError>>()?;
    Design::from_parts(&site, joints, members).map_err(ShareError::Invalid)
}

pub fn encode(design: &Design) -> String {
    let packed = miniz_oxide::deflate::compress_to_vec(to_json(design).as_bytes(), 9);
    base64url_encode(&packed)
}

pub fn decode(text: &str) -> Result<Design, ShareError> {
    let code = text
        .rsplit_once(LINK_KEY)
        .map_or(text, |(_, c)| c)
        .trim()
        .trim_end_matches('/');
    if code.starts_with('{') {
        return from_json(code);
    }
    let packed = base64url_decode(code).ok_or(ShareError::Encoding)?;
    let json = miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, 1 << 20)
        .map_err(|_| ShareError::Encoding)?;
    let json = String::from_utf8(json).map_err(|_| ShareError::Encoding)?;
    from_json(&json)
}

pub fn link_fragment(design: &Design) -> String {
    format!("#{LINK_KEY}{}", encode(design))
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 3);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, &b)| acc | (b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|&a| a == c)? as u32;
        acc = (acc << 6 | v) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits & 0xff) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site::SiteId;

    fn sample() -> Design {
        let site = SiteId::Stayed.site();
        let mut d = Design::new(&site);
        let j = d.add_joint(&site, Point::new(20.25, 6.5)).unwrap();
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        d.add_member(
            1,
            j,
            Stock {
                material: MaterialId::Quenched,
                section: Section::new(Shape::Bar, 45).unwrap(),
            },
        )
        .unwrap();
        d.add_member(site.fixed.len() - 2, j, Stock::DEFAULT)
            .unwrap();
        d
    }

    #[test]
    fn json_round_trips() {
        let d = sample();
        assert_eq!(from_json(&to_json(&d)).unwrap(), d);
    }

    #[test]
    fn links_round_trip_with_or_without_the_url() {
        let d = sample();
        let frag = link_fragment(&d);
        assert_eq!(decode(&frag).unwrap(), d);
        let url = format!("https://example.com/critical/{frag}");
        assert_eq!(decode(&url).unwrap(), d);
        assert!(
            frag.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"#=-_".contains(&b))
        );
    }

    #[test]
    fn base64url_round_trips_every_length() {
        for n in 0..40u8 {
            let bytes: Vec<u8> = (0..n).map(|i| i.wrapping_mul(37).wrapping_add(n)).collect();
            assert_eq!(base64url_decode(&base64url_encode(&bytes)).unwrap(), bytes);
        }
    }

    #[test]
    fn tampered_designs_are_rejected_not_trusted() {
        let bad_site = r#"{"v":1,"site":"moon","joints":[],"members":[]}"#;
        assert!(matches!(
            from_json(bad_site),
            Err(ShareError::UnknownSite(_))
        ));
        let bad_joint = r#"{"v":1,"site":"creek","joints":[[12,100]],"members":[]}"#;
        assert_eq!(
            from_json(bad_joint),
            Err(ShareError::Invalid(EditError::OutsideSite))
        );
        let bad_member = r#"{"v":1,"site":"creek","joints":[],"members":[[0,99,0,0,30]]}"#;
        assert_eq!(
            from_json(bad_member),
            Err(ShareError::Invalid(EditError::NoSuchJoint))
        );
        let bad_size = r#"{"v":1,"site":"creek","joints":[],"members":[[0,1,0,0,31]]}"#;
        assert_eq!(from_json(bad_size), Err(ShareError::BadStock));
        assert_eq!(decode("#d=!!!"), Err(ShareError::Encoding));
        assert!(matches!(
            from_json(r#"{"v":9,"site":"creek","joints":[],"members":[]}"#),
            Err(ShareError::Version(9))
        ));
    }
}
