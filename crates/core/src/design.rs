use crate::geom::Point;
use crate::material::Stock;
use crate::site::{Site, SiteId};

pub const MAX_JOINTS: usize = 150;
pub const MAX_MEMBERS: usize = 300;
pub const MIN_MEMBER_LENGTH: f64 = 0.5;
const SAME_POINT: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    pub a: usize,
    pub b: usize,
    pub stock: Stock,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub site: SiteId,
    pub joints: Vec<Point>,
    pub members: Vec<Member>,
    fixed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditError {
    OutsideSite,
    JointExists,
    TooManyJoints,
    TooManyMembers,
    SameJoint,
    MemberExists,
    TooShort,
    FixedJoint,
    NoSuchJoint,
    NoSuchMember,
}

impl EditError {
    pub fn message(self) -> &'static str {
        match self {
            EditError::OutsideSite => "這裡不能放節點：超出場地範圍或在地面下",
            EditError::JointExists => "這個位置已經有節點",
            EditError::TooManyJoints => "節點數已達上限",
            EditError::TooManyMembers => "桿件數已達上限",
            EditError::SameJoint => "桿件的兩端要是不同的節點",
            EditError::MemberExists => "這兩個節點之間已經有桿件",
            EditError::TooShort => "桿件太短（至少 0.5 公尺）",
            EditError::FixedJoint => "橋面與支承節點是固定的，不能移動或刪除",
            EditError::NoSuchJoint => "找不到這個節點",
            EditError::NoSuchMember => "找不到這根桿件",
        }
    }
}

impl Design {
    pub fn new(site: &Site) -> Self {
        Design {
            site: site.id,
            joints: site.fixed.iter().map(|f| f.at).collect(),
            members: Vec::new(),
            fixed: site.fixed.len(),
        }
    }

    pub fn fixed_count(&self) -> usize {
        self.fixed
    }

    pub fn is_fixed(&self, joint: usize) -> bool {
        joint < self.fixed
    }

    pub fn length(&self, member: usize) -> f64 {
        let m = &self.members[member];
        self.joints[m.a].dist(self.joints[m.b])
    }

    pub fn find_joint(&self, p: Point) -> Option<usize> {
        self.joints.iter().position(|j| j.dist(p) < SAME_POINT)
    }

    pub fn find_member(&self, a: usize, b: usize) -> Option<usize> {
        self.members
            .iter()
            .position(|m| (m.a == a && m.b == b) || (m.a == b && m.b == a))
    }

    pub fn add_joint(&mut self, site: &Site, p: Point) -> Result<usize, EditError> {
        if !site.can_place(p) {
            return Err(EditError::OutsideSite);
        }
        if self.find_joint(p).is_some() {
            return Err(EditError::JointExists);
        }
        if self.joints.len() >= MAX_JOINTS {
            return Err(EditError::TooManyJoints);
        }
        self.joints.push(p);
        Ok(self.joints.len() - 1)
    }

    pub fn add_member(&mut self, a: usize, b: usize, stock: Stock) -> Result<usize, EditError> {
        if a >= self.joints.len() || b >= self.joints.len() {
            return Err(EditError::NoSuchJoint);
        }
        if a == b {
            return Err(EditError::SameJoint);
        }
        if self.find_member(a, b).is_some() {
            return Err(EditError::MemberExists);
        }
        if self.joints[a].dist(self.joints[b]) < MIN_MEMBER_LENGTH {
            return Err(EditError::TooShort);
        }
        if self.members.len() >= MAX_MEMBERS {
            return Err(EditError::TooManyMembers);
        }
        self.members.push(Member { a, b, stock });
        Ok(self.members.len() - 1)
    }

    pub fn remove_member(&mut self, member: usize) -> Result<(), EditError> {
        if member >= self.members.len() {
            return Err(EditError::NoSuchMember);
        }
        self.members.remove(member);
        Ok(())
    }

    pub fn remove_joint(&mut self, joint: usize) -> Result<(), EditError> {
        if joint >= self.joints.len() {
            return Err(EditError::NoSuchJoint);
        }
        if self.is_fixed(joint) {
            return Err(EditError::FixedJoint);
        }
        self.members.retain(|m| m.a != joint && m.b != joint);
        self.joints.remove(joint);
        for m in &mut self.members {
            if m.a > joint {
                m.a -= 1;
            }
            if m.b > joint {
                m.b -= 1;
            }
        }
        Ok(())
    }

    pub fn move_joint(&mut self, site: &Site, joint: usize, p: Point) -> Result<(), EditError> {
        if joint >= self.joints.len() {
            return Err(EditError::NoSuchJoint);
        }
        if self.is_fixed(joint) {
            return Err(EditError::FixedJoint);
        }
        if !site.can_place(p) {
            return Err(EditError::OutsideSite);
        }
        if let Some(other) = self.find_joint(p)
            && other != joint
        {
            return Err(EditError::JointExists);
        }
        let short = self.members.iter().any(|m| {
            let other = if m.a == joint {
                m.b
            } else if m.b == joint {
                m.a
            } else {
                return false;
            };
            self.joints[other].dist(p) < MIN_MEMBER_LENGTH
        });
        if short {
            return Err(EditError::TooShort);
        }
        self.joints[joint] = p;
        Ok(())
    }

    pub fn joint_degree(&self, joint: usize) -> usize {
        self.members
            .iter()
            .filter(|m| m.a == joint || m.b == joint)
            .count()
    }

    pub(crate) fn from_parts(
        site: &Site,
        extra: Vec<Point>,
        members: Vec<Member>,
    ) -> Result<Self, EditError> {
        let mut d = Design::new(site);
        for p in extra {
            d.add_joint(site, p)?;
        }
        for m in members {
            d.add_member(m.a, m.b, m.stock)?;
        }
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valley() -> (Site, Design) {
        let site = SiteId::Valley.site();
        let d = Design::new(&site);
        (site, d)
    }

    #[test]
    fn fixed_joints_cannot_be_moved_or_deleted() {
        let (site, mut d) = valley();
        assert_eq!(d.remove_joint(0), Err(EditError::FixedJoint));
        assert_eq!(
            d.move_joint(&site, 1, Point::new(4.0, 1.0)),
            Err(EditError::FixedJoint)
        );
    }

    #[test]
    fn deleting_a_joint_takes_its_members_and_keeps_others_pointing_right() {
        let (site, mut d) = valley();
        let top = d.add_joint(&site, Point::new(4.0, 4.0)).unwrap();
        let top2 = d.add_joint(&site, Point::new(8.0, 4.0)).unwrap();
        d.add_member(0, top, Stock::DEFAULT).unwrap();
        d.add_member(top, top2, Stock::DEFAULT).unwrap();
        d.add_member(top2, 2, Stock::DEFAULT).unwrap();
        d.remove_joint(top).unwrap();
        assert_eq!(d.members.len(), 1);
        let m = d.members[0];
        assert_eq!(d.joints[m.a], Point::new(8.0, 4.0));
        assert_eq!(d.joints[m.b], Point::new(8.0, 0.0));
    }

    #[test]
    fn duplicate_and_degenerate_members_are_rejected() {
        let (_, mut d) = valley();
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        assert_eq!(
            d.add_member(1, 0, Stock::DEFAULT),
            Err(EditError::MemberExists)
        );
        assert_eq!(
            d.add_member(2, 2, Stock::DEFAULT),
            Err(EditError::SameJoint)
        );
    }

    #[test]
    fn joints_outside_the_site_are_rejected() {
        let (site, mut d) = valley();
        assert_eq!(
            d.add_joint(&site, Point::new(10.0, 20.0)),
            Err(EditError::OutsideSite)
        );
        assert_eq!(
            d.add_joint(&site, Point::new(4.0, 0.0)),
            Err(EditError::JointExists)
        );
    }

    #[test]
    fn moving_a_joint_cannot_make_a_member_too_short() {
        let (site, mut d) = valley();
        let j = d.add_joint(&site, Point::new(4.0, 4.0)).unwrap();
        d.add_member(1, j, Stock::DEFAULT).unwrap();
        assert_eq!(
            d.move_joint(&site, j, Point::new(4.0, 0.25)),
            Err(EditError::TooShort)
        );
        assert!(d.move_joint(&site, j, Point::new(4.0, 3.0)).is_ok());
    }
}
