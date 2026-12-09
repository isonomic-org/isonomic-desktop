// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The window's easing curves, evaluated by Isonomic UI's easing.

/// Away gently, across evenly, and a long soft landing: for something
/// crossing the window, whose whole path should be seen.
pub const CARRY: [f32; 4] = [0.35, 0., 0.15, 1.];

/// Already moving as it comes over the window's edge, then a long soft
/// landing: for something arriving from outside.
pub const ARRIVE: [f32; 4] = [0.2, 0.6, 0.2, 1.];

/// Slow to start, then gone: for something leaving the window.
pub const DEPART: [f32; 4] = [0.5, 0., 0.9, 0.5];

/// A curve above, the eased value at `x`: Isonomic UI's own cubic bezier,
/// so the window and the kit ease the same way.
pub fn ease([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    crate::base::animation::cubic_bezier(x1, y1, x2, y2)(x.clamp(0., 1.))
}

/// How far through a step that starts at `start` and lasts `length` the
/// time `now` is, from 0 to 1.
pub fn progress(now: f32, start: f32, length: f32) -> f32 {
    ((now - start) / length).clamp(0., 1.)
}

/// `from` to `to`, `t` of the way.
pub fn between(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn a_carry_is_gentle_at_both_ends() {
        assert!(ease(CARRY, 0.1) < 0.1 && ease(CARRY, 0.9) > 0.9);
        assert!(ease(ARRIVE, 0.1) > 0.1);
        assert!(close(ease(CARRY, 0.), 0.));
        assert!(close(ease(CARRY, 1.), 1.));
        assert!(close(ease([0., 0., 1., 1.], 0.4), 0.4));
    }

    #[test]
    fn progress_is_held_at_both_ends() {
        assert_eq!(progress(1., 2., 4.), 0.);
        assert!(close(progress(3., 2., 4.), 0.25));
        assert_eq!(progress(9., 2., 4.), 1.);
        assert!(close(between(10., 20., 0.5), 15.));
    }
}
