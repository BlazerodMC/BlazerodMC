//! Keeps identical light arrays once: every chunk of a flat world has the same.

use std::collections::VecDeque;
use std::sync::Arc;

use super::{ChunkLight, SectionLight};

/// How many arrays are remembered: a few differ on flat terrain, and on rough terrain almost none
/// comes back, so a longer table would only cost more on every miss.
const KEPT: usize = 16;

/// The arrays met lately. Sharing is safe: the engine copies an array before writing into it.
#[derive(Debug, Default)]
pub(super) struct Shared(VecDeque<Arc<[u8; 2048]>>);

impl Shared {
    /// Replaces each array of `light` by an equal one met before, or remembers it.
    pub(super) fn share(&mut self, light: &mut ChunkLight) {
        for section in light.sky.iter_mut().chain(&mut light.block) {
            let (SectionLight::Data(data) | SectionLight::Waiting(data)) = section else {
                continue;
            };
            let found = self.0.iter().position(|kept| kept == data);
            match found.and_then(|i| self.0.remove(i)) {
                Some(kept) => *data = kept,
                None => self.0.truncate(KEPT - 1),
            }
            // The latest used first.
            self.0.push_front(data.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light(value: u8) -> ChunkLight {
        let mut light = ChunkLight::absent(1);
        light.sky[0] = SectionLight::Data(Arc::new([value; 2048]));
        light.block[0] = SectionLight::Waiting(Arc::new([value; 2048]));
        light
    }

    fn arrays(light: &ChunkLight) -> [&Arc<[u8; 2048]>; 2] {
        [&light.sky[0], &light.block[0]].map(|section| match section {
            SectionLight::Data(data) | SectionLight::Waiting(data) => data,
            _ => panic!("no array"),
        })
    }

    #[test]
    fn equal_arrays_become_one_and_keep_their_form() {
        let mut shared = Shared::default();
        let (mut first, mut second) = (light(1), light(1));
        shared.share(&mut first);
        shared.share(&mut second);
        assert_eq!(second, light(1));
        let [sky, block] = arrays(&second);
        assert!(Arc::ptr_eq(sky, arrays(&first)[0]) && Arc::ptr_eq(sky, block));
    }

    #[test]
    fn only_the_latest_are_remembered() {
        let mut shared = Shared::default();
        let mut oldest = light(0);
        shared.share(&mut oldest);
        for value in 1..=KEPT as u8 {
            shared.share(&mut light(value));
        }
        assert_eq!(shared.0.len(), KEPT);
        let mut again = light(0);
        shared.share(&mut again);
        assert!(!Arc::ptr_eq(arrays(&again)[0], arrays(&oldest)[0]));
    }
}
