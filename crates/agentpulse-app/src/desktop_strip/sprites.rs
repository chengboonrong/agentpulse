//! The strip's 48×32 working-cat cells: the coat-painted cat sprites from
//! `agentpulse-animation` (already an indexed palette: outline, body, shade,
//! belly, eye, accent), composed with fixed-colour pixel props. Each
//! `(coat, eye, pose, frame)` is painted once and kept as runs of colour.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use agentpulse_animation::{CatState, Look, Sprite, frames};

use super::Pose;
use crate::ui::{Run, pixel_runs};

pub const CELL_W: usize = 48;
pub const CELL_H: usize = 32;
/// Every pose loops over four frames.
pub const FRAMES: usize = 4;

type Px = Option<[u8; 4]>;

const fn c(v: u32) -> [u8; 4] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}
const WOOD: [u8; 4] = c(0x8b5a2b);
const WOOD_DARK: [u8; 4] = c(0x5c3a1a);
const CASE: [u8; 4] = c(0xc8c2b0);
const CASE_DARK: [u8; 4] = c(0x8e8878);
const SCREEN: [u8; 4] = c(0x10261a);
const PHOSPHOR: [u8; 4] = c(0x5cff7a);
const KEYS: [u8; 4] = c(0x3a3a44);
const KEY_CAP: [u8; 4] = c(0x8a8a98);
const SPARK: [u8; 4] = c(0xffe45c);
const BELT: [u8; 4] = c(0x202024);
const BELT_TICK: [u8; 4] = c(0x9a9aa8);
const FRAME: [u8; 4] = c(0x55555f);
const SPEED: [u8; 4] = c(0x3ce0ff);
const BADGE: [u8; 4] = c(0xff3c8e);
const BADGE_DARK: [u8; 4] = c(0xa01c58);
const WHITE: [u8; 4] = c(0xffffff);
const ZZZ: [u8; 4] = c(0xcfe3ff);

struct Cell(Vec<Px>);

impl Cell {
    fn new() -> Self {
        Cell(vec![None; CELL_W * CELL_H])
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
        for yy in y.max(0)..(y + h).min(CELL_H as i32) {
            for xx in x.max(0)..(x + w).min(CELL_W as i32) {
                self.0[yy as usize * CELL_W + xx as usize] = Some(color);
            }
        }
    }

    /// Draws a painted sprite with its top-left at `(ox, oy)`; clear pixels stay.
    fn blit(&mut self, sprite: &Sprite, look: Look, ox: i32, oy: i32) {
        let w = sprite.width();
        for (i, p) in look.paint(sprite).into_iter().enumerate() {
            if let Some(p) = p {
                self.rect((i % w) as i32 + ox, (i / w) as i32 + oy, 1, 1, p);
            }
        }
    }

    /// `rows` of `#` as `color`, top-left at `(ox, oy)`.
    fn glyph(&mut self, rows: &[&str], ox: i32, oy: i32, color: [u8; 4]) {
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.bytes().enumerate() {
                if ch == b'#' {
                    self.rect(ox + x as i32, oy + y as i32, 1, 1, color);
                }
            }
        }
    }

    /// Desk, keyboard and CRT: the station for typing, waiting and sleeping.
    /// `screen_on` lights the CRT with code lines that move with `i`.
    fn desk(&mut self, i: usize, screen_on: bool) {
        self.rect(34, 9, 13, 12, CASE_DARK);
        self.rect(34, 9, 12, 11, CASE);
        self.rect(36, 11, 8, 7, SCREEN);
        if screen_on {
            for (row, len) in [(12, 3 + i % 3), (14, 6 - i % 2), (16, 2 + (i + 1) % 4)] {
                self.rect(37, row, len as i32, 1, PHOSPHOR);
            }
        }
        self.rect(38, 20, 4, 2, CASE_DARK);
        self.rect(20, 22, 28, 2, WOOD);
        self.rect(20, 23, 28, 1, WOOD_DARK);
        self.rect(22, 24, 2, 8, WOOD_DARK);
        self.rect(44, 24, 2, 8, WOOD_DARK);
        self.rect(24, 21, 10, 1, KEYS);
        for x in (25..33).step_by(2) {
            self.rect(x, 21, 1, 1, KEY_CAP);
        }
    }
}

/// The cat frame each pose draws, from the menu bar cat's loops.
fn cat_frame(pose: Pose, i: usize) -> &'static Sprite {
    let loop_ = frames(match pose {
        Pose::Type => CatState::Sitting,
        Pose::Sprint => CatState::Sprinting,
        Pose::Wait => CatState::LookingAround,
        Pose::Sleep => CatState::Sleeping,
    });
    &loop_[i % loop_.len()]
}

/// Where each pose draws its cat's top-left corner in the cell.
fn cat_at(pose: Pose) -> (i32, i32) {
    match pose {
        // Sitting behind the desk, facing the screen.
        Pose::Type | Pose::Wait => (-2, 16),
        Pose::Sprint => (4, 12),
        // Curled up on the keyboard.
        Pose::Sleep => (8, 5),
    }
}

/// The typing paws: two 2×1 blocks over the keys, one raised each frame.
fn paws(i: usize) -> [(i32, i32); 2] {
    let (left_up, right_up) = if i.is_multiple_of(2) { (0, 1) } else { (1, 0) };
    [(24, 20 - left_up), (28, 20 - right_up)]
}

/// One cell's pixels, row-major, `CELL_W` × `CELL_H`.
pub fn compose(look: Look, pose: Pose, i: usize) -> Vec<Px> {
    let i = i % FRAMES;
    let mut cell = Cell::new();
    let sprite = cat_frame(pose, i);
    let (cx, cy) = cat_at(pose);
    match pose {
        Pose::Type | Pose::Wait => {
            cell.blit(sprite, look, cx, cy);
            cell.desk(i, pose == Pose::Type);
            if pose == Pose::Type {
                // Paws taking turns on the keys, and sparks off them.
                for (x, y) in paws(i) {
                    cell.rect(x, y, 2, 1, look.palette().body);
                }
                cell.rect(25 + (i as i32 * 3) % 7, 18 - (i % 2) as i32, 1, 1, SPARK);
                cell.rect(29 - (i as i32 * 2) % 5, 17 + (i % 2) as i32, 1, 1, SPARK);
            } else {
                let bounce = [0, 1, 2, 1][i];
                cell.rect(16, 3 + bounce, 9, 11, BADGE_DARK);
                cell.rect(16, 3 + bounce, 8, 10, BADGE);
                cell.glyph(&["##", "##", "##", "##", "", "##"], 19, 5 + bounce, WHITE);
            }
        }
        Pose::Sprint => {
            for (row, len) in [(15, 6), (19, 4), (23, 7)] {
                let shift = (i as i32 * 2) % 4;
                cell.rect(shift, row, len - shift, 1, SPEED);
            }
            cell.rect(40, 14, 2, 14, FRAME);
            cell.rect(36, 14, 6, 2, FRAME);
            cell.blit(sprite, look, cx, cy);
            cell.rect(0, 28, 44, 2, BELT);
            // Ticks run backwards under the cat.
            for x in (0..44).step_by(6) {
                cell.rect(x + 5 - (i as i32 * 2) % 6, 28, 2, 1, BELT_TICK);
            }
            cell.rect(0, 30, 44, 2, FRAME);
        }
        Pose::Sleep => {
            cell.desk(i, false);
            cell.blit(sprite, look, cx, cy);
            // Two blocky Zs drifting up, half a cycle apart.
            let z = ["###", ".#.", "###"];
            cell.glyph(&z, 36, 7 - i as i32, ZZZ);
            cell.glyph(&z, 41, 3 - ((i + 2) % FRAMES) as i32, ZZZ);
        }
    }
    cell.0
}

/// [`compose`] as runs, memoised per coat, eye, pose and frame.
pub fn runs(look: Look, pose: Pose, i: usize) -> Arc<[Run]> {
    type Key = (&'static str, Option<&'static str>, Pose, usize);
    static CACHE: LazyLock<Mutex<HashMap<Key, Arc<[Run]>>>> = LazyLock::new(Default::default);
    let i = i % FRAMES;
    let key = (look.coat.id, look.eye.map(|e| e.id), pose, i);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    // ponytail: a handful of looks are on screen at once; cleared wholesale if someone browses them all.
    if cache.len() >= 4096 {
        cache.clear();
    }
    cache
        .entry(key)
        .or_insert_with(|| pixel_runs(&compose(look, pose, i), CELL_W).into())
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentpulse_animation::{COATS, EYES, Ink};

    /// Pixels the cat (and its typing paws) may cover in a pose's frame.
    fn cat_mask(pose: Pose, i: usize) -> Vec<bool> {
        let sprite = cat_frame(pose, i);
        let (ox, oy) = cat_at(pose);
        let mut mask = vec![false; CELL_W * CELL_H];
        let mut mark = |x: i32, y: i32| {
            if (0..CELL_W as i32).contains(&x) && (0..CELL_H as i32).contains(&y) {
                mask[y as usize * CELL_W + x as usize] = true;
            }
        };
        for y in 0..sprite.height() {
            for x in 0..sprite.width() {
                if sprite.ink(x, y) != Ink::Clear {
                    mark(x as i32 + ox, y as i32 + oy);
                }
            }
        }
        if pose == Pose::Type {
            for (x, y) in paws(i) {
                mark(x, y);
                mark(x + 1, y);
            }
        }
        mask
    }

    #[test]
    fn every_coat_and_eye_repaints_only_the_cat() {
        let base = Look::default_for(agentpulse_core::Provider::ClaudeCode);
        for pose in Pose::ALL {
            for i in 0..FRAMES {
                let reference = compose(base, pose, i);
                let mask = cat_mask(pose, i);
                assert!(mask.iter().any(|&m| m), "{pose:?} {i}: no cat");
                let has_eye = (0..cat_frame(pose, i).height()).any(|y| {
                    (0..cat_frame(pose, i).width())
                        .any(|x| cat_frame(pose, i).ink(x, y) == Ink::Eye)
                });
                for coat in COATS {
                    for eye in std::iter::once(None).chain(EYES.iter().map(Some)) {
                        let look = Look { coat, eye };
                        let px = compose(look, pose, i);
                        assert_eq!(px.len(), CELL_W * CELL_H);
                        for (n, (p, r)) in px.iter().zip(&reference).enumerate() {
                            if !mask[n] {
                                assert_eq!(
                                    p, r,
                                    "{} {pose:?} {i}: prop pixel {n} changed",
                                    coat.id
                                );
                            }
                        }
                        if has_eye {
                            let want = look.palette().eye;
                            assert!(
                                px.contains(&Some(want)),
                                "{} {:?} {pose:?} {i}: eye colour missing",
                                coat.id,
                                eye.map(|e| e.id)
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn frames_differ_and_runs_are_memoised() {
        let look = Look::default_for(agentpulse_core::Provider::Codex);
        for pose in Pose::ALL {
            let all: Vec<_> = (0..FRAMES).map(|i| compose(look, pose, i)).collect();
            assert!(
                all.windows(2).all(|w| w[0] != w[1]),
                "{pose:?} does not animate"
            );
            let a = runs(look, pose, 1);
            assert!(Arc::ptr_eq(&a, &runs(look, pose, 1 + FRAMES)));
            assert!(!Arc::ptr_eq(&a, &runs(look, pose, 2)));
        }
    }
}
