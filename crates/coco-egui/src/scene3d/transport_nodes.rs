//! The CCR-81's transport on the renderer side: at upload,
//! [`TransportNodes::build`] keeps what posing the recorder takes (its
//! node tree at rest, the clips `transport.rs` names, its draw slots);
//! a prepare whose [`TransportPose`] differs from the one drawn rewrites
//! the slots under a node the change moved ([`TransportNodes::changed`]).

use glam::Mat4;
use serde_json::{Map, Value};

use super::clip::{Channel, Clip, Property};
use super::layout::DrawNode;
use super::model::{Model, Transform};
use super::transport::{
    CASSETTE_PREFIX, CLIP_COUNTS_PER_SECOND, COUNT_OFFSET, COUNTER_CLIP, COUNTER_NODE,
    COUNTER_READINGS, COUNTS_PER_TAKE_UP_TURN, DOOR_CLIP, EJECT_KEY_NODE, KEY_NAMES, KEYS,
    REEL_NODES, REELS, REELS_FAST_FORWARD_CLIP, REELS_PLAY_CLIP, REELS_REWIND_CLIP, ReelRates,
    TAKE_UP, TransportPose, TransportTimings, key_clip, reel_axis,
};
use super::{Role, SceneSpec};

/// One draw slot of the recorder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    slot: usize,
    node: usize,
    /// Whether it is part of the cassette.
    cassette: bool,
}

/// A reel's rotation channel in [`REELS_PLAY_CLIP`], a loop the pose
/// indexes by how far the reel turned.
#[derive(Debug, Clone, PartialEq)]
struct ReelLoop {
    channel: Channel,
    /// Turns over the loop, nonzero.
    turns: f32,
}

/// The counter's clip and how a reading maps onto it.
#[derive(Debug, Clone, PartialEq)]
struct Counter {
    clip: Clip,
    /// Readings a second of the clip, positive.
    counts_per_second: f32,
    offset: f32,
}

/// Everything posing the recorder takes.
#[derive(Debug, Clone, PartialEq)]
pub struct TransportNodes {
    /// The recorder's nodes at rest, by node.
    rest: Vec<Transform>,
    parents: Vec<Option<usize>>,
    /// Where the recorder stands.
    root: Mat4,
    keys: [Option<Clip>; KEYS],
    door: Option<Clip>,
    eject_key: Option<usize>,
    reels: [Option<ReelLoop>; REELS],
    counter: Option<Counter>,
    slots: Vec<Slot>,
    timings: TransportTimings,
}

impl TransportNodes {
    /// The recorder of `spec` posed from its `models` (in `spec`'s
    /// order), with its slots in `draws` (their
    /// [`super::layout::draw_nodes`]); `None` without a recorder.
    pub fn build(spec: &SceneSpec, models: &[&Model], draws: &[DrawNode]) -> Option<Self> {
        let device = spec
            .devices
            .iter()
            .position(|device| device.role == Role::Recorder)?;
        let model = models[device];
        let own = draws.iter().enumerate().filter(|(_, d)| d.model == device);
        let slots: Vec<Slot> = own
            .map(|(slot, draw)| Slot {
                slot,
                node: draw.node,
                cassette: in_cassette(model, draw.node),
            })
            .collect();
        let root = draws
            .iter()
            .find(|draw| draw.model == device)
            .map_or(Mat4::IDENTITY, |draw| draw.root);
        let keys = KEY_NAMES.map(|name| model.clip(&key_clip(name)).cloned());
        let reels = std::array::from_fn(|reel| reel_loop(model, reel));
        let mut nodes = TransportNodes {
            rest: model.nodes.iter().map(|node| node.local).collect(),
            parents: model.nodes.iter().map(|node| node.parent).collect(),
            root,
            keys,
            door: model.clip(DOOR_CLIP).cloned(),
            eject_key: model.node(EJECT_KEY_NODE),
            reels,
            counter: counter(model),
            slots,
            timings: TransportTimings::default(),
        };
        nodes.timings = nodes.measure(model);
        Some(nodes)
    }

    /// How long the clips run and how fast the reels and counter go.
    pub fn timings(&self) -> TransportTimings {
        self.timings
    }

    /// The slots whose world transform `to` draws otherwise than `from`,
    /// with that transform: zero for the cassette's while it is hidden.
    pub fn changed(&self, from: &TransportPose, to: &TransportPose) -> Vec<(usize, Mat4)> {
        let (before, after) = (self.locals(from), self.locals(to));
        let moved: Vec<bool> = before.iter().zip(&after).map(|(a, b)| a != b).collect();
        let shown = from.cassette != to.cassette;
        self.slots
            .iter()
            .filter(|slot| (slot.cassette && shown) || self.under_moved(slot.node, &moved))
            .map(|slot| {
                let world = if slot.cassette && !to.cassette {
                    Mat4::ZERO
                } else {
                    self.root * self.world(slot.node, &after)
                };
                (slot.slot, world)
            })
            .collect()
    }

    /// Each node's local transform in `pose`, by node.
    pub fn locals(&self, pose: &TransportPose) -> Vec<Transform> {
        let mut locals = self.rest.clone();
        for (clip, &time) in self.keys.iter().zip(&pose.keys) {
            if let Some(clip) = clip {
                clip.apply(time, &mut locals, |_| true);
            }
        }
        if let Some(door) = &self.door {
            let tap = pose.eject_tap;
            door.apply(pose.door, &mut locals, |c| {
                tap || Some(c.node) != self.eject_key
            });
        }
        for (reel, &phase) in self.reels.iter().zip(&pose.reels) {
            if let Some(reel) = reel {
                let phase = phase.rem_euclid(1.0);
                let channel = &reel.channel;
                let local = &mut locals[channel.node];
                channel.apply(phase * channel.duration(), local);
            }
        }
        if let Some(counter) = &self.counter {
            let reading = (counter.offset + pose.counter).rem_euclid(COUNTER_READINGS);
            let time = reading / counter.counts_per_second;
            counter.clip.apply(time, &mut locals, |_| true);
        }
        locals
    }

    /// `node`'s transform in the recorder's root space with `locals`.
    fn world(&self, node: usize, locals: &[Transform]) -> Mat4 {
        let mut matrix = locals[node].matrix();
        let mut parent = self.parents[node];
        while let Some(index) = parent {
            matrix = locals[index].matrix() * matrix;
            parent = self.parents[index];
        }
        matrix
    }

    /// Whether `node` or one of its ancestors is `moved`.
    fn under_moved(&self, node: usize, moved: &[bool]) -> bool {
        let mut current = Some(node);
        while let Some(index) = current {
            if moved[index] {
                return true;
            }
            current = self.parents[index];
        }
        false
    }

    /// The timings of `model`'s clips.
    fn measure(&self, model: &Model) -> TransportTimings {
        let length = |clip: &Option<Clip>| clip.as_ref().map_or(0.0, Clip::duration);
        let play = reel_rates(model, REELS_PLAY_CLIP);
        let per_turn = model
            .node(COUNTER_NODE)
            .and_then(|node| number(&model.nodes[node].extras, COUNTS_PER_TAKE_UP_TURN))
            .unwrap_or(0.0);
        TransportTimings {
            key_press: std::array::from_fn(|key| length(&self.keys[key])),
            door: length(&self.door),
            reel_loop_turns: std::array::from_fn(|reel| {
                self.reels[reel].as_ref().map_or(0.0, |reel| reel.turns)
            }),
            play,
            rewind: reel_rates(model, REELS_REWIND_CLIP),
            fast_forward: reel_rates(model, REELS_FAST_FORWARD_CLIP),
            counts_per_play_second: play[TAKE_UP] * per_turn,
        }
    }
}

/// Whether `node` is the cassette's or lies under one of its nodes.
fn in_cassette(model: &Model, node: usize) -> bool {
    let mut current = Some(node);
    while let Some(index) = current {
        if model.nodes[index].name.starts_with(CASSETTE_PREFIX) {
            return true;
        }
        current = model.nodes[index].parent;
    }
    false
}

/// The rotation channel of `clip` on `reel`'s spin node.
fn reel_channel<'m>(model: &'m Model, clip: &str, reel: usize) -> Option<&'m Channel> {
    let node = model.node(REEL_NODES[reel])?;
    model.clip(clip)?.channel(node, Property::Rotation)
}

/// `reel`'s loop in [`REELS_PLAY_CLIP`], when it turns.
fn reel_loop(model: &Model, reel: usize) -> Option<ReelLoop> {
    let channel = reel_channel(model, REELS_PLAY_CLIP, reel)?;
    let turns = channel.turns(reel_axis());
    (turns != 0.0 && channel.duration() > 0.0).then(|| ReelLoop {
        channel: channel.clone(),
        turns,
    })
}

/// How fast each reel turns in `clip`, in turns a second.
fn reel_rates(model: &Model, clip: &str) -> ReelRates {
    std::array::from_fn(|reel| {
        reel_channel(model, clip, reel)
            .filter(|channel| channel.duration() > 0.0)
            .map_or(0.0, |channel| {
                channel.turns(reel_axis()) / channel.duration()
            })
    })
}

/// The counter, when the model has its clip and a positive
/// [`CLIP_COUNTS_PER_SECOND`].
fn counter(model: &Model) -> Option<Counter> {
    let extras = &model.nodes[model.node(COUNTER_NODE)?].extras;
    let counts_per_second = number(extras, CLIP_COUNTS_PER_SECOND).filter(|&rate| rate > 0.0)?;
    Some(Counter {
        clip: model.clip(COUNTER_CLIP)?.clone(),
        counts_per_second,
        offset: number(extras, COUNT_OFFSET).unwrap_or(0.0),
    })
}

/// Extra `key` of `extras` as a finite f32.
fn number(extras: &Map<String, Value>, key: &str) -> Option<f32> {
    let value = extras.get(key)?.as_f64()? as f32;
    value.is_finite().then_some(value)
}

#[cfg(test)]
#[path = "transport_nodes_test.rs"]
mod tests;

#[cfg(test)]
#[path = "transport_installed_test.rs"]
mod installed_tests;
