//! A GLB's animation clips, decoded (`gltf_anim.rs`): each clip a set of
//! channels, each channel one node property's keyframes. The renderer
//! samples them at a time of its choosing ([`Clip::apply`]) instead of
//! playing them: the CCR-81's transport (`transport.rs`) holds a key's
//! press clip at how far the key is down, and the counter's clip at the
//! reading it shows.

use glam::{Quat, Vec3, Vec4};

use super::model::Transform;

/// The node property a channel animates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Property {
    Translation,
    Rotation,
    Scale,
}

/// How a channel goes from one keyframe to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interpolation {
    /// Holds each keyframe until the next.
    Step,
    /// Straight between keyframes (spherical for rotations). glTF's cubic
    /// splines decode to this, over their keyframe values: the bundle has
    /// none.
    Linear,
}

/// One node property's keyframes.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub node: usize,
    pub property: Property,
    pub interpolation: Interpolation,
    /// Keyframe times in seconds, ascending.
    pub times: Vec<f32>,
    /// One value per time: a quaternion (x, y, z, w) for a rotation, else
    /// a vector in x, y, z.
    pub values: Vec<Vec4>,
}

impl Channel {
    /// The time of the last keyframe.
    pub fn duration(&self) -> f32 {
        self.times.last().copied().unwrap_or(0.0)
    }

    /// The value at `time`, held at the first and last keyframes outside
    /// them; `None` without keyframes.
    pub fn sample(&self, time: f32) -> Option<Vec4> {
        let first = *self.values.first()?;
        let after = self.times.partition_point(|&t| t <= time);
        if after == 0 {
            return Some(first);
        }
        let (before, from) = (after - 1, self.values[after - 1]);
        let Some(&to) = self.values.get(after) else {
            return Some(from);
        };
        if self.interpolation == Interpolation::Step {
            return Some(from);
        }
        let span = self.times[after] - self.times[before];
        let t = if span > 0.0 {
            (time - self.times[before]) / span
        } else {
            1.0
        };
        Some(match self.property {
            Property::Rotation => Vec4::from(quat(from).slerp(quat(to), t)),
            Property::Translation | Property::Scale => from.lerp(to, t),
        })
    }

    /// `local` with this channel's property at `time`.
    pub fn apply(&self, time: f32, local: &mut Transform) {
        let Some(value) = self.sample(time) else {
            return;
        };
        match self.property {
            Property::Translation => local.translation = value.truncate(),
            Property::Rotation => local.rotation = quat(value),
            Property::Scale => local.scale = value.truncate(),
        }
    }

    /// How many turns a rotation channel makes about `axis` (in the
    /// node's parent frame) from its first keyframe to its last, positive
    /// counterclockwise looking down `axis`: the sum of the turns between
    /// neighboring keyframes, each the shorter way. 0 for any other
    /// property.
    pub fn turns(&self, axis: Vec3) -> f32 {
        if self.property != Property::Rotation {
            return 0.0;
        }
        let radians: f32 = self
            .values
            .windows(2)
            .map(|pair| {
                let step = quat(pair[1]) * quat(pair[0]).inverse();
                // The shorter way: w ≥ 0 keeps the angle within ±π.
                let step = if step.w < 0.0 { -step } else { step };
                let (step_axis, angle) = step.to_axis_angle();
                angle * step_axis.dot(axis).signum()
            })
            .sum();
        radians / std::f32::consts::TAU
    }
}

/// A named set of channels that play together.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Clip {
    pub name: String,
    pub channels: Vec<Channel>,
}

impl Clip {
    /// The time of the clip's last keyframe.
    pub fn duration(&self) -> f32 {
        self.channels
            .iter()
            .map(Channel::duration)
            .fold(0.0, f32::max)
    }

    /// The channel of `property` on `node`.
    pub fn channel(&self, node: usize, property: Property) -> Option<&Channel> {
        self.channels
            .iter()
            .find(|channel| channel.node == node && channel.property == property)
    }

    /// Sets each node of `locals` (indexed by node) that a channel
    /// accepted by `only` animates to the clip at `time`.
    pub fn apply(&self, time: f32, locals: &mut [Transform], only: impl Fn(&Channel) -> bool) {
        for channel in self.channels.iter().filter(|channel| only(channel)) {
            if let Some(local) = locals.get_mut(channel.node) {
                channel.apply(time, local);
            }
        }
    }
}

/// `value` as a quaternion (x, y, z, w), normalized: glTF only asks
/// rotations to be unit length within rounding.
fn quat(value: Vec4) -> Quat {
    Quat::from_vec4(value).normalize()
}

#[cfg(test)]
#[path = "clip_test.rs"]
mod tests;
