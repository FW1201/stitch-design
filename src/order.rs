//! The shortest way through a free choice of objects.
//! Only the sewing order changes. The stitches themselves stay as they are.
use crate::{dst::*, model::*, production::*};
use anyhow::{Result, ensure};

/// What a calculated order changes: needle travel in mm and thread changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Saving {
    pub travel: [f64; 2],
    pub changes: [usize; 2],
    /// The objects that were chosen, at their new places.
    pub ids: Vec<usize>,
    pub moved: bool,
}
/// The square millimetres an object touches, sorted.
fn cells(l: &Layer) -> Vec<(i32, i32)> {
    let mut v = vec![];
    let mut last = None;
    for p in &l.points {
        let q = (p.x + l.x, p.y + l.y);
        if p.op == Kind::Sew {
            let (x, y) = last.unwrap_or(q);
            let n = ((q.0 - x).abs().max((q.1 - y).abs()) / 5).clamp(1, 64);
            for i in 0..=n {
                let at = (x + (q.0 - x) * i / n, y + (q.1 - y) * i / n);
                v.push((at.0.div_euclid(10), at.1.div_euclid(10)));
            }
        }
        last = Some(q);
    }
    v.sort_unstable();
    v.dedup();
    v
}
/// Whether one object lies on the other or right beside it, so that the order shows.
fn touch(a: &[(i32, i32)], b: &[(i32, i32)]) -> bool {
    let (few, many) = if a.len() < b.len() { (a, b) } else { (b, a) };
    few.iter().any(|&(x, y)| {
        (-1..=1).any(|i| (-1..=1).any(|j| many.binary_search(&(x + i, y + j)).is_ok()))
    })
}
/// Objects that are always sewn one after the other.
struct Unit {
    from: usize,
    to: usize,
    free: bool,
    start: [f64; 2],
    end: [f64; 2],
}
impl Project {
    /// Needle travel without stitches in mm, and the number of thread changes.
    pub fn travel(&self) -> Result<(f64, usize)> {
        let v = expand(&route(&self.layers, &self.profile)?, self.trim)?;
        let way = crate::sheet::inspect(&v, self.trim, &self.profile)
            .sections
            .iter()
            .map(|s| s.travel)
            .sum();
        Ok((way, self.schedule(&self.layers).len().saturating_sub(1)))
    }
    /// Sews the chosen objects in the order with the fewest thread changes and the least
    /// travel. Objects that touch keep their order, and no other object changes its place.
    pub fn arrange_set(&mut self, ids: &[usize]) -> Result<Saving> {
        let n = self.layers.len();
        let mut ids: Vec<_> = ids.iter().copied().filter(|&i| i < n).collect();
        ids.sort_unstable();
        ids.dedup();
        ensure!(ids.len() >= 2, "請選取兩件以上，才有順序可以計算");
        ensure!(ids.len() <= 2000, "一次最多計算 2000 件");
        ensure!(
            ids.iter().all(|&i| !self.layers[i].locked),
            "選取範圍含鎖定物件，請先解除鎖定"
        );
        let mut next = self.clone();
        next.sync_colors();
        let before = next.travel()?;
        let order = next.shortest(&ids);
        let stay = Saving {
            travel: [before.0; 2],
            changes: [before.1; 2],
            ids: ids.clone(),
            moved: false,
        };
        if order.iter().copied().eq(0..n) {
            return Ok(stay);
        }
        // A stop between objects of one colour was put there on purpose.
        let stop = |p: &Project, i: usize| {
            i > 0 && p.layers[i].color && p.layers[i].inks.first() == p.layers[i - 1].inks.last()
        };
        let stops: Vec<_> = (0..n).map(|i| stop(&next, i)).collect();
        let layers = next.layers.clone();
        next.layers = order.iter().map(|&i| layers[i].clone()).collect();
        for at in 0..n {
            let ink = at > 0 && next.layers[at].inks.first() != next.layers[at - 1].inks.last();
            next.layers[at].color = ink || (at > 0 && stops[order[at]]);
        }
        next.sync_colors();
        let after = next.travel()?;
        if after.1 > before.1 || (after.1 == before.1 && after.0 > before.0 - 0.05) {
            return Ok(stay);
        }
        *self = next;
        Ok(Saving {
            travel: [before.0, after.0],
            changes: [before.1, after.1],
            ids: (0..n)
                .filter(|&at| ids.binary_search(&order[at]).is_ok())
                .collect(),
            moved: true,
        })
    }
    fn shortest(&self, ids: &[usize]) -> Vec<usize> {
        let layers = &self.layers;
        let n = layers.len();
        let mut units: Vec<Unit> = vec![];
        for (i, l) in layers.iter().enumerate() {
            if i > 0 && l.link == Link::Sew {
                units.last_mut().unwrap().to = i + 1;
            } else {
                units.push(Unit {
                    from: i,
                    to: i + 1,
                    free: false,
                    start: [0.; 2],
                    end: [0.; 2],
                });
            }
        }
        for u in &mut units {
            let set = u.from..u.to;
            u.free = set.clone().all(|i| ids.binary_search(&i).is_ok());
            let mut sewn = layers[set]
                .iter()
                .flat_map(|l| l.points.iter().map(move |p| (l, p)))
                .filter(|(_, p)| p.op == Kind::Sew)
                .map(|(l, p)| [(p.x + l.x) as f64, (p.y + l.y) as f64]);
            let first = sewn.next();
            u.free &= first.is_some();
            u.start = first.unwrap_or_default();
            u.end = sewn.next_back().unwrap_or(u.start);
        }
        let m = units.len();
        let area: Vec<Vec<_>> = units
            .iter()
            .map(|u| {
                let mut v: Vec<_> = layers[u.from..u.to].iter().flat_map(cells).collect();
                v.sort_unstable();
                v.dedup();
                v
            })
            .collect();
        // `over[b]` lists what has to be sewn before `b`.
        let over: Vec<Vec<usize>> = (0..m)
            .map(|b| {
                (0..b)
                    .filter(|&a| (units[a].free || units[b].free) && touch(&area[a], &area[b]))
                    .collect()
            })
            .collect();
        // Everything that has to come before a fixed object, also through others.
        let needs = |f: usize| {
            let mut all = vec![false; m];
            let mut todo = over[f].clone();
            while let Some(a) = todo.pop() {
                if units[a].free && !std::mem::replace(&mut all[a], true) {
                    todo.extend(&over[a]);
                }
            }
            all
        };
        let fixed: Vec<(usize, Vec<bool>)> = (0..m)
            .filter(|&f| !units[f].free)
            .map(|f| (f, needs(f)))
            .filter(|(_, v)| v.contains(&true))
            .collect();
        let ink = |a: usize, b: usize| {
            layers[units[a].to - 1].inks.last() != layers[units[b].from].inks.first()
        };
        let far = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let mut done = vec![false; m];
        let mut out: Vec<usize> = vec![];
        for at in 0..m {
            if !units[at].free {
                done[at] = true;
                out.push(at);
                continue;
            }
            // What a later fixed object lies on must not miss its last chance.
            let hurry = fixed.iter().filter(|(f, _)| *f > at).find(|(f, v)| {
                let left = (0..m).filter(|&a| v[a] && !done[a]).count();
                left > 0 && left >= (at..*f).filter(|&s| units[s].free).count()
            });
            let last = out.last().copied();
            let from = last.map_or([0.; 2], |a| units[a].end);
            let pick = (0..m)
                .filter(|&a| units[a].free && !done[a])
                .filter(|&a| hurry.is_none_or(|(_, v)| v[a]))
                .filter(|&a| over[a].iter().all(|&b| done[b]))
                .min_by(|&a, &b| {
                    let key =
                        |c: usize| (last.is_some_and(|l| ink(l, c)), far(from, units[c].start));
                    let (a, b) = (key(a), key(b));
                    a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
                });
            let Some(a) = pick else {
                return (0..n).collect();
            };
            done[a] = true;
            out.push(a);
        }
        // Moving single objects to a better place removes most of the long ways back.
        let cost = |a: Option<&usize>, b: Option<&usize>| match (a, b) {
            (Some(&a), Some(&b)) => {
                far(units[a].end, units[b].start) + if ink(a, b) { 1e5 } else { 0. }
            }
            (None, Some(&b)) => far([0.; 2], units[b].start),
            (Some(&a), None) => far(units[a].end, [0.; 2]),
            _ => 0.,
        };
        for _ in 0..8 {
            let mut better = false;
            for i in 0..m {
                let a = out[i];
                if !units[a].free {
                    continue;
                }
                let prev = i.checked_sub(1).and_then(|j| out.get(j));
                let gain = cost(prev, Some(&a)) + cost(Some(&a), out.get(i + 1))
                    - cost(prev, out.get(i + 1));
                let mut best = (1e-6, i);
                for back in [true, false] {
                    let mut j = i;
                    while let Some(step) =
                        (if back { j.checked_sub(1) } else { Some(j + 1) }).filter(|&s| s < m)
                    {
                        let b = out[step];
                        let tied = if back {
                            over[a].contains(&b)
                        } else {
                            over[b].contains(&a)
                        };
                        if !units[b].free || tied {
                            break;
                        }
                        j = step;
                        let (l, r) = if back {
                            (j.checked_sub(1).and_then(|s| out.get(s)), out.get(j))
                        } else {
                            (out.get(j), out.get(j + 1))
                        };
                        let save = gain + cost(l, r) - cost(l, Some(&a)) - cost(Some(&a), r);
                        if save > best.0 {
                            best = (save, j);
                        }
                    }
                }
                if best.1 != i {
                    let a = out.remove(i);
                    out.insert(best.1, a);
                    better = true;
                }
            }
            if !better {
                break;
            }
        }
        // The rules hold by construction. This keeps the old order should one be missed.
        let mut place = vec![0; m];
        for (at, &a) in out.iter().enumerate() {
            place[a] = at;
        }
        let holds = (0..m).all(|b| over[b].iter().all(|&a| place[a] < place[b]))
            && (0..m).all(|f| units[f].free || place[f] == f);
        if !holds {
            return (0..n).collect();
        }
        out.iter()
            .flat_map(|&a| units[a].from..units[a].to)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(x: i32, rgb: [u8; 3]) -> Layer {
        let v = (0..12).map(|i| Point::new((i % 2) * 40, i * 4, Kind::Sew));
        let mut l = Layer::new(&format!("{x}"), v.collect());
        l.x = x;
        l.color = true;
        l.inks = vec![Spool {
            rgb,
            ..Spool::new(0)
        }];
        l
    }
    const RED: [u8; 3] = [200, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 200];
    fn names(p: &Project) -> Vec<&str> {
        p.layers.iter().map(|l| l.name.as_str()).collect()
    }
    fn project(v: &[(i32, [u8; 3])]) -> Project {
        let mut p = Project {
            hoop: [300., 200.],
            layers: v.iter().map(|&(x, c)| block(x, c)).collect(),
            ..Default::default()
        };
        p.sync_colors();
        p
    }
    #[test]
    fn the_chosen_objects_get_the_shortest_way() -> Result<()> {
        let mut p = project(&[(0, RED), (900, RED), (100, RED), (800, RED), (200, RED)]);
        let old = p.clone();
        let s = p.arrange_set(&[0, 1, 2, 3, 4])?;
        assert!(s.moved && s.travel[1] < s.travel[0] * 0.7, "{s:?}");
        assert_eq!(s.ids, [0, 1, 2, 3, 4]);
        assert_eq!(s.travel, [old.travel()?.0, p.travel()?.0]);
        // A second run finds nothing left to gain.
        let again = p.clone();
        assert!(!p.arrange_set(&[0, 1, 2, 3, 4])?.moved && p == again);
        // The others stay at their places in the order.
        let mut p = old.clone();
        let s = p.arrange_set(&[1, 2, 4])?;
        assert_eq!((names(&p)[0], names(&p)[3]), ("0", "800"));
        assert!(s.moved);
        // Every stitch is still there.
        let mut v = names(&p);
        v.sort_unstable();
        assert_eq!(v, ["0", "100", "200", "800", "900"]);
        Ok(())
    }
    #[test]
    fn colours_are_sewn_together() -> Result<()> {
        let mut p = project(&[(0, RED), (100, BLUE), (200, RED), (300, BLUE)]);
        let s = p.arrange_set(&[0, 1, 2, 3])?;
        assert_eq!(s.changes, [3, 1]);
        let rgb: Vec<_> = p.schedule(&p.layers).iter().map(|s| s.rgb).collect();
        assert_eq!(rgb, [RED, BLUE]);
        for l in &p.layers {
            let old: i32 = l.name.parse().unwrap();
            assert_eq!(l.inks[0].rgb, if old % 200 == 0 { RED } else { BLUE });
        }
        Ok(())
    }
    #[test]
    fn what_lies_on_top_stays_on_top() -> Result<()> {
        // The blue one lies on the first red one, the last red one on the blue one.
        let mut p = project(&[(0, RED), (20, BLUE), (40, RED), (600, BLUE)]);
        let old = p.clone();
        p.arrange_set(&[0, 1, 2, 3])?;
        let at = |s| names(&p).iter().position(|n| *n == s).unwrap();
        assert!(at("0") < at("20") && at("20") < at("40"));
        // Also against an object that was not chosen.
        let mut p = old;
        p.arrange_set(&[0, 2, 3])?;
        assert_eq!(names(&p)[1], "20");
        assert_eq!(names(&p)[0], "0");
        Ok(())
    }
    #[test]
    fn sewn_links_and_locks_are_kept() -> Result<()> {
        let mut p = project(&[(0, RED), (900, RED), (940, RED), (100, RED), (1000, RED)]);
        p.layers[2].color = false;
        p.layers[2].link = Link::Sew;
        p.sync_colors();
        p.arrange_set(&[0, 1, 2, 3, 4])?;
        let at = names(&p).iter().position(|n| *n == "900").unwrap();
        assert_eq!(names(&p)[at + 1], "940");
        p.layers[1].locked = true;
        let old = p.clone();
        assert!(p.arrange_set(&[0, 1, 2]).is_err() && p == old);
        assert!(p.arrange_set(&[0]).is_err());
        Ok(())
    }
}
