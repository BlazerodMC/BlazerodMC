//! How what a creature decides turns into its head, its body and its jumps: `LookControl`,
//! `BodyRotationControl` and `JumpControl`.

use blazerod_worldgen::mth;

use super::Mob;

/// `getMaxHeadYRot`, `getMaxHeadXRot` and `getHeadRotSpeed`.
const HEAD_AROUND: f32 = 75.0;
const HEAD_UP: f32 = 40.0;
const HEAD_SPEED: f32 = 10.0;
/// `getJumpPower`, and what one tick of swimming up adds.
const JUMP_POWER: f64 = 0.42_f32 as f64;
const SWIM_UP: f64 = 0.04_f32 as f64;
/// `noJumpDelay`.
const JUMP_DELAY: u8 = 10;
#[derive(Debug, Clone, Default)]
pub(crate) struct Control {
    /// Where to look, and for how many ticks still.
    wanted: [f64; 3],
    /// How fast the head turns sideways to get there, when it is not at its own pace.
    speed: Option<f32>,
    cooldown: u8,
    /// A command has just turned the head: it is left as it is for this tick.
    held: bool,
    pub(crate) jump: bool,
    /// `jumping`, as the last tick left it.
    pub(super) jumping: bool,
    jump_delay: u8,
    /// `yBodyRot`, which only the server's own clamps use.
    pub(crate) body_yaw: f32,
    stable: u32,
    stable_head: f32,
}

impl Control {
    /// Where it looks and how fast it turns there.
    #[cfg(test)]
    pub(crate) fn aim(&self) -> ([f64; 3], Option<f32>) {
        (self.wanted, self.speed)
    }

    pub(crate) fn look_at(&mut self, at: [f64; 3]) {
        self.wanted = at;
        self.speed = None;
        self.cooldown = 2;
    }

    /// [`Self::look_at`], turning the head by `speed` degrees a tick at most.
    #[cfg(test)]
    pub(super) fn looks_at(&self) -> ([f64; 3], Option<f32>) {
        (self.wanted, self.speed)
    }

    pub(crate) fn look_at_by(&mut self, at: [f64; 3], speed: f32) {
        self.look_at(at);
        self.speed = Some(speed);
    }

    /// `disableLookControlThisTick`.
    pub(crate) fn hold(&mut self) {
        self.held = true;
    }
}

/// Radians to degrees as vanilla writes it: in `double`, rounded after.
fn degrees(radians: f64) -> f32 {
    (radians * 180.0 / f64::from(std::f32::consts::PI)) as f32
}

/// `Mth.wrapDegrees`.
pub(super) fn wrap(angle: f32) -> f32 {
    let turned = angle % 360.0;
    if turned >= 180.0 {
        turned - 360.0
    } else if turned < -180.0 {
        turned + 360.0
    } else {
        turned
    }
}

/// `rotateTowards`: from `from` to `to`, by `most` degrees at most.
fn towards(from: f32, to: f32, most: f32) -> f32 {
    from + wrap(to - from).clamp(-most, most)
}

/// `Mth.rotateIfNecessary`: `base`, brought within `most` degrees of `target`.
fn within(base: f32, target: f32, most: f32) -> f32 {
    target - wrap(target - base).clamp(-most, most)
}

impl Mob {
    /// `LookControl.tick`.
    pub(super) fn turn_head(&mut self) {
        if std::mem::take(&mut self.control.held) {
            return;
        }
        self.pitch = 0.0;
        if self.control.cooldown == 0 {
            self.head_yaw = towards(self.head_yaw, self.control.body_yaw, HEAD_SPEED);
        } else {
            self.control.cooldown -= 1;
            let [x, y, z] = self.position;
            let [dx, dy, dz] = [
                self.control.wanted[0] - x,
                self.control.wanted[1] - (y + self.eye_height()),
                self.control.wanted[2] - z,
            ];
            let far = |v: f64| v.abs() > f64::from(1.0e-5_f32);
            if far(dx) || far(dz) {
                let yaw = degrees(mth::atan2(dz, dx)) - 90.0;
                self.head_yaw =
                    towards(self.head_yaw, yaw, self.control.speed.unwrap_or(HEAD_SPEED));
            }
            let level = (dx * dx + dz * dz).sqrt();
            if far(dy) || far(level) {
                let pitch = -degrees(mth::atan2(dy, level));
                self.pitch = towards(self.pitch, pitch, HEAD_UP);
            }
        }
        if !self.walk.done() {
            self.head_yaw = within(self.head_yaw, self.control.body_yaw, HEAD_AROUND);
        }
    }

    /// The jump of `aiStep`: up in a fluid deep enough, else from the ground.
    pub(super) fn jump(&mut self, (water, lava): (f64, f64)) {
        self.control.jump_delay = self.control.jump_delay.saturating_sub(1);
        self.control.jumping = std::mem::take(&mut self.control.jump);
        if !self.control.jumping {
            self.control.jump_delay = 0;
            return;
        }
        let needed = if self.on_ground { self.shallow() } else { 0.0 };
        if self.magma() && lava > needed && water <= needed {
            self.body.velocity[1] = self.magma_leap(JUMP_POWER, true);
            self.needs_sync = true;
        } else if water > needed || lava > needed {
            self.body.velocity[1] += SWIM_UP;
        } else if self.on_ground && self.control.jump_delay == 0 {
            self.body.velocity[1] = if self.magma() {
                self.magma_leap(JUMP_POWER, false)
            } else {
                JUMP_POWER.max(self.body.velocity[1])
            };
            self.needs_sync = true;
            self.control.jump_delay = JUMP_DELAY;
        }
    }

    /// `BodyRotationControl`: the body follows the way walked, else the head.
    pub(super) fn turn_body(&mut self, moved: bool) {
        let control = &mut self.control;
        if moved {
            control.body_yaw = self.yaw;
            self.head_yaw = within(self.head_yaw, control.body_yaw, HEAD_AROUND);
            control.stable_head = self.head_yaw;
            control.stable = 0;
        } else if (self.head_yaw - control.stable_head).abs() > 15.0 {
            control.stable = 0;
            control.stable_head = self.head_yaw;
            control.body_yaw = within(control.body_yaw, self.head_yaw, HEAD_AROUND);
        } else {
            control.stable = control.stable.saturating_add(1);
            if control.stable > 10 {
                let done = ((control.stable - 10) as f32 / 10.0).clamp(0.0, 1.0);
                let left = HEAD_AROUND * (1.0 - done);
                control.body_yaw = within(control.body_yaw, self.head_yaw, left);
            }
        }
    }
}

#[cfg(test)]
mod tests;
