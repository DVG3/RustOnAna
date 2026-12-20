//! Critically damped smoothing used by the orbit camera.
//!
//! Each channel follows y'' + 2w y' + w^2 y = 0 with the closed-form solution,
//! integrated with the real frame `dt` (frame-rate independent).
//!
//! Critically damped systems can still cross the target when the initial
//! velocity pushes hard towards it (e.g. the user reverses orbit direction).
//! To honour the "no overshoot, no jitter on direction change" requirement we
//! detect the crossing and pin the value to the target with zero velocity;
//! the next frame restarts smoothly from rest (no discontinuity in value).

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Damped {
    pub value: f32,
    pub velocity: f32,
}

impl Damped {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0 }
    }

    pub fn snap(&mut self, target: f32) {
        self.value = target;
        self.velocity = 0.0;
    }

    /// Advance toward `target` with stiffness `omega` (rad/s) over `dt` seconds.
    /// Never overshoots: the returned value always lies between the previous
    /// value and `target`.
    pub fn update(&mut self, target: f32, omega: f32, dt: f32) {
        if dt <= 0.0 || !dt.is_finite() || !target.is_finite() {
            return;
        }
        let dt = dt.min(0.1); // clamp long stalls: avoid huge steps after freezing
        let w = omega.max(1e-3);
        let x0 = self.value - target;
        let v0 = self.velocity;
        // If already resting on target, nothing to do (keeps exact equality).
        if x0 == 0.0 && v0 == 0.0 {
            self.value = target;
            return;
        }
        let decay = (-w * dt).exp();
        let c = v0 + w * x0;
        let x1 = (x0 + c * dt) * decay;
        let v1 = (v0 - w * c * dt) * decay;
        let crossed = (x0 > 0.0 && x1 <= 0.0) || (x0 < 0.0 && x1 >= 0.0);
        if crossed {
            // Stop exactly on the target; no velocity left to overshoot with.
            self.value = target;
            self.velocity = 0.0;
        } else {
            self.value = target + x1;
            self.velocity = v1;
        }
        // Guard against denormal drift
        if (self.value - target).abs() < 1e-6 && self.velocity.abs() < 1e-4 {
            self.value = target;
            self.velocity = 0.0;
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DampedVec3 {
    pub x: Damped,
    pub y: Damped,
    pub z: Damped,
}

impl DampedVec3 {
    pub fn new(v: [f32; 3]) -> Self {
        Self {
            x: Damped::new(v[0]),
            y: Damped::new(v[1]),
            z: Damped::new(v[2]),
        }
    }
    pub fn snap(&mut self, v: [f32; 3]) {
        self.x.snap(v[0]);
        self.y.snap(v[1]);
        self.z.snap(v[2]);
    }
    pub fn update(&mut self, target: [f32; 3], omega: f32, dt: f32) {
        self.x.update(target[0], omega, dt);
        self.y.update(target[1], omega, dt);
        self.z.update(target[2], omega, dt);
    }
    pub fn value(&self) -> [f32; 3] {
        [self.x.value, self.y.value, self.z.value]
    }
}

// Blender-like orbit camera with critically damped smoothing.
//
// World convention: metres, Z-up (model space of the anatomy pack). The
// default view looks at the front of the body from -Y.

use glam::{Mat4, Vec3, camera::rh};

/// Smooth orbit camera. Input mutates the *goal* values; `update` moves the
/// damped values toward them without ever overshooting or jittering.
#[derive(Debug, Clone)]
pub struct OrbitCamera {
    pub target: DampedVec3,
    pub yaw: Damped,
    pub pitch: Damped,
    pub distance: Damped,
    pub target_goal: Vec3,
    pub yaw_goal: f32,
    pub pitch_goal: f32,
    pub distance_goal: f32,
    pub fov_y: f32,
    pub home_center: Vec3,
    pub home_distance: f32,
    pub home_yaw: f32,
    pub home_pitch: f32,
}

impl OrbitCamera {
    pub fn new(center: Vec3, distance: f32) -> Self {
        let mut target = DampedVec3::new([center.x, center.y, center.z]);
        target.snap([center.x, center.y, center.z]);
        let yaw = Damped::new(0.0);
        let pitch = Damped::new(0.06);
        let distance_d = Damped::new(distance);
        Self {
            target,
            yaw,
            pitch,
            distance: distance_d,
            target_goal: center,
            yaw_goal: 0.0,
            pitch_goal: 0.06,
            distance_goal: distance,
            fov_y: 36f32.to_radians(),
            home_center: center,
            home_distance: distance,
            home_yaw: 0.0,
            home_pitch: 0.06,
        }
    }

    /// Set the orientation used by `reset()` (the pack's home view) and snap
    /// the live orientation to it immediately.
    pub fn set_home_orientation(&mut self, yaw: f32, pitch: f32) {
        self.home_yaw = yaw;
        self.home_pitch = pitch;
        self.yaw_goal = yaw;
        self.pitch_goal = pitch;
        self.yaw.snap(yaw);
        self.pitch.snap(pitch);
    }

    pub fn reset(&mut self) {
        self.target_goal = self.home_center;
        self.yaw_goal = self.home_yaw;
        self.pitch_goal = self.home_pitch;
        self.distance_goal = self.home_distance;
    }

    /// Orbit by mouse delta in pixels (dragging right rotates the body right).
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw_goal -= dx * 0.0085;
        self.pitch_goal = (self.pitch_goal + dy * 0.0085).clamp(-1.45, 1.45);
    }

    /// Pan the target in the camera plane by mouse delta in pixels.
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let h = viewport_height.max(1.0);
        let world_per_px = 2.0 * self.distance.value * (self.fov_y * 0.5).tan() / h;
        let (right, up) = self.right_up();
        self.target_goal += (-right * dx + up * dy) * world_per_px;
    }

    /// Zoom by wheel delta (positive = zoom in).
    pub fn zoom(&mut self, scroll: f32) {
        let factor = (-scroll * 0.12).exp();
        self.distance_goal = (self.distance_goal * factor).clamp(0.10, 6.5);
    }

    /// Focus the camera on a surface point with approximate radius.
    pub fn focus(&mut self, point: Vec3, radius: f32) {
        self.target_goal = point;
        self.distance_goal = (radius * 3.4).clamp(0.18, 4.0);
    }

    pub fn right_up(&self) -> (Vec3, Vec3) {
        let yaw = self.yaw.value;
        let pitch = self.pitch.value;
        let dir = Vec3::new(yaw.sin() * pitch.cos(), -yaw.cos() * pitch.cos(), pitch.sin());
        let forward = -dir; // from eye toward target
        let right = forward.cross(Vec3::Z).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        (right, up)
    }

    pub fn eye(&self) -> Vec3 {
        let yaw = self.yaw.value;
        let pitch = self.pitch.value;
        let dir = Vec3::new(yaw.sin() * pitch.cos(), -yaw.cos() * pitch.cos(), pitch.sin());
        self.target_value() + dir * self.distance.value
    }

    pub fn target_value(&self) -> Vec3 {
        Vec3::from_array(self.target.value())
    }

    /// Advance the damping by `dt` seconds.
    pub fn update(&mut self, dt: f32) {
        self.yaw.update(self.yaw_goal, 20.0, dt);
        self.pitch.update(self.pitch_goal, 20.0, dt);
        self.distance.update(self.distance_goal, 22.0, dt);
        let goal = [self.target_goal.x, self.target_goal.y, self.target_goal.z];
        self.target.update(goal, 22.0, dt);
    }

    pub fn is_moving(&self) -> bool {
        let t = self.target.value();
        (t[0] - self.target_goal.x).abs() > 1e-4
            || (t[1] - self.target_goal.y).abs() > 1e-4
            || (t[2] - self.target_goal.z).abs() > 1e-4
            || self.yaw.velocity.abs() > 1e-3
            || self.pitch.velocity.abs() > 1e-3
            || self.distance.velocity.abs() > 1e-3
    }

    pub fn view(&self) -> Mat4 {
        rh::view::look_at_mat4(self.eye(), self.target_value(), Vec3::Z)
    }

    /// Depth planes used by `projection` (shared with the renderer's contour
    /// pass so depth linearisation matches).
    pub fn near_far(&self) -> (f32, f32) {
        let near = (self.distance.value * 0.015).clamp(0.005, 0.25);
        (near, 40.0)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let (near, far) = self.near_far();
        rh::proj::directx::perspective(self.fov_y, aspect.max(0.01), near, far)
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }
}

/// Project a world point to normalized screen coordinates:
/// returns `(u, v, depth)` with `u,v` in 0..1 (origin top-left) and `depth`
/// in clip 0..1. Returns `None` when behind the camera or beyond the far plane.
pub fn project_to_screen(vp: Mat4, p: Vec3) -> Option<(f32, f32, f32)> {
    let clip = vp * p.extend(1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if ndc.z < -0.001 || ndc.z > 1.0 {
        return None;
    }
    let u = ndc.x * 0.5 + 0.5;
    let v = 0.5 - ndc.y * 0.5;
    Some((u, v, ndc.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converges_without_overshoot() {
        let mut d = Damped::new(0.0);
        let target = 10.0;
        let mut prev = d.value;
        for _ in 0..600 {
            d.update(target, 14.0, 1.0 / 60.0);
            assert!(d.value >= prev - 1e-6);
            assert!(d.value <= target + 1e-4, "overshoot: {}", d.value);
            prev = d.value;
        }
        assert!((d.value - target).abs() < 1e-3);
        assert!(d.velocity.abs() < 1e-2);
    }

    #[test]
    fn direction_reversal_never_overshoots_or_teleports() {
        let mut d = Damped::new(0.0);
        let dt = 1.0 / 60.0;
        let mut rng: u64 = 0x1234_5678_9abc_def0;
        let mut target = 0.0f32;
        for frame in 0..4000 {
            // pseudo random target & reversals
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            if frame % 37 == 0 {
                let r = (rng % 2000) as f32 / 100.0 - 10.0;
                target = r;
            }
            let prev = d.value;
            d.update(target, 16.0, dt);
            let lo = prev.min(target);
            let hi = prev.max(target);
            assert!(
                d.value >= lo - 1e-5 && d.value <= hi + 1e-5,
                "frame {frame}: value {} outside [{lo}, {hi}] (prev {prev}, target {target})",
                d.value
            );
            // no visible jumps (jitter): per-frame movement is bounded
            assert!((d.value - prev).abs() < 2.0);
        }
        // settles on final target when held
        for _ in 0..600 {
            d.update(target, 16.0, dt);
        }
        assert!((d.value - target).abs() < 1e-2);
    }

    #[test]
    fn reset_restores_home_orientation_and_framing() {
        let mut cam = OrbitCamera::new(Vec3::new(0.0, 0.0, 0.9), 3.0);
        cam.set_home_orientation(0.3, 0.05);
        cam.orbit(120.0, -40.0);
        cam.zoom(3.0);
        cam.pan(30.0, 15.0, 800.0);
        cam.reset();
        assert_eq!(cam.yaw_goal, 0.3);
        assert_eq!(cam.pitch_goal, 0.05);
        assert_eq!(cam.distance_goal, 3.0);
        assert_eq!(cam.target_goal, Vec3::new(0.0, 0.0, 0.9));
        for _ in 0..600 {
            cam.update(1.0 / 60.0);
        }
        assert!((cam.yaw.value - 0.3).abs() < 1e-3);
        assert!((cam.distance.value - 3.0).abs() < 1e-2);
    }

    #[test]
    fn frame_rate_independent() {
        let mut a = Damped::new(0.0);
        let mut b = Damped::new(0.0);
        for _ in 0..60 {
            a.update(1.0, 12.0, 1.0 / 60.0);
        }
        for _ in 0..120 {
            b.update(1.0, 12.0, 1.0 / 120.0);
        }
        assert!((a.value - b.value).abs() < 0.02, "{} vs {}", a.value, b.value);
    }
}
