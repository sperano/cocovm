//! The pointer on the scene's parts: which part it hovers, which it
//! holds down, and the [`Action`]s pressing and releasing them make for
//! the app to apply. The view never touches the machine itself.

use std::path::PathBuf;
use std::sync::Arc;

use glam::{Vec2, Vec3};

use super::drives::DRIVES;
use super::orbit::{Orbit, SceneGeometry};
use super::pick::{Part, PickScene};

/// What the view asks the app to do to the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The primary button went down on `Part`.
    Press(Part),
    /// The primary button came up after pressing `Part`, wherever the
    /// pointer then was.
    Release(Part),
    /// The empty cartridge slot was clicked: the app picks a ROM pak and
    /// hands it to [`super::View3D::insert_cartridge`].
    PickCartridge,
    /// The slot's cartridge finished sliding out: empty the port.
    EjectCartridge,
    /// The ROM pak at the path finished sliding into the empty slot:
    /// insert it.
    InsertCartridge(PathBuf),
}

/// The pointer's state on the parts.
#[derive(Debug, Default)]
pub struct Interaction {
    hovered: Option<Part>,
    held: Option<Part>,
    /// The last pick and its result, reused while nothing it depends on
    /// moves: a pick tests up to every triangle under the pointer.
    last: Option<(Query, Option<Part>)>,
}

/// What a pick depends on.
#[derive(Debug, Clone)]
struct Query {
    scene: Arc<PickScene>,
    bounds: Option<(Vec3, Vec3)>,
    screen: Option<(Vec3, Vec3)>,
    orbit: Orbit,
    aspect: f32,
    ndc: Vec2,
    doors: [f32; DRIVES],
}

impl PartialEq for Query {
    /// The same scene by identity: comparing its triangles would cost
    /// more than the pick.
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.scene, &other.scene)
            && self.bounds == other.bounds
            && self.screen == other.screen
            && self.orbit == other.orbit
            && self.aspect == other.aspect
            && self.ndc == other.ndc
            && self.doors == other.doors
    }
}

impl Interaction {
    /// The part at `ndc` (normalized device coordinates, +Y up) of a
    /// viewport `aspect` wide, seeing `geometry` from `orbit` with each
    /// drive door as far open as `doors` draws it; `None` before the
    /// scene is ready.
    pub fn part_at(
        &mut self,
        geometry: &SceneGeometry,
        orbit: Orbit,
        aspect: f32,
        ndc: Vec2,
        doors: [f32; DRIVES],
    ) -> Option<Part> {
        let scene = geometry.pick.as_ref()?;
        let query = Query {
            scene: scene.clone(),
            bounds: geometry.bounds,
            screen: geometry.screen,
            orbit,
            aspect,
            ndc,
            doors,
        };
        if let Some((last, part)) = &self.last
            && *last == query
        {
            return *part;
        }
        let (origin, direction) = orbit.camera(geometry, aspect).ray(aspect, ndc);
        let part = scene.pick_with_doors(origin, direction, doors);
        self.last = Some((query, part));
        part
    }

    /// The part under the pointer this frame; `None` off the view.
    pub fn hover(&mut self, part: Option<Part>) {
        self.hovered = part;
    }

    /// The primary button went down over `part`: presses it unless one
    /// is held already or there is none.
    pub fn press(&mut self, part: Option<Part>) -> Option<Action> {
        if self.held.is_some() {
            return None;
        }
        self.held = part;
        part.map(Action::Press)
    }

    /// The primary button came up: releases the held part.
    pub fn release(&mut self) -> Option<Action> {
        self.held.take().map(Action::Release)
    }

    /// Drops the held part without a release: the app already let go of
    /// what it pressed (focus loss).
    pub fn let_go(&mut self) {
        self.held = None;
    }

    /// The part to light up: the held one, else the hovered one.
    pub fn highlight(&self) -> Option<Part> {
        self.held.or(self.hovered)
    }

    /// Whether a part is held down, so dragging must not turn the camera.
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// The part under the pointer this frame.
    #[cfg(test)]
    pub fn hovered(&self) -> Option<Part> {
        self.hovered
    }
}

#[cfg(test)]
#[path = "interact_test.rs"]
mod tests;
