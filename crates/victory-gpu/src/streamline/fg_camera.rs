//! The camera's movement in a frame, from the title's fullscreen velocity
//! pass: taken at the draw's recording, kept in the order the lists are
//! submitted in, and given to the upscaling the present after them takes
//! ([`super::fg_depth`]).
//!
//! From Slaktarn700/SlaktarnVI (`framegen/camera.rs`, GPL-3.0-or-later); only
//! what the depth pass reads is kept.

use std::sync::Mutex;

use crate::host::HostList;

/// From a point of this frame's view to the frame before's clip space: each
/// of `x`, `y` and `w` (the view depth) there is its row times
/// `(ndc.x * z, ndc.y * z, z, 1)`, z the view depth now. `moved`: how far the
/// camera came in the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reprojection {
    pub(crate) rows: [[f32; 4]; 3],
    pub(crate) moved: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct Sample {
    before: Reprojection,
    viewport: [f32; 2],
    projection_offset: [f32; 2],
}

const BUFFER_SIZE: u32 = 480;
/// Row-vector matrices: the view (no translation), the projection, the view's
/// inverse with the translation, then of the frame before, about this frame's
/// camera: the view (56), the projection (72) and, at 104, their product.
type Words = [f32; BUFFER_SIZE as usize / 4];
const MAX_CANDIDATES: usize = 16;
static CANDIDATES: Mutex<Vec<Sample>> = Mutex::new(Vec::new());

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.into_iter().zip(b).map(|(x, y)| x * y).sum()
}

fn vec3(words: &Words, at: usize) -> [f32; 3] {
    [words[at], words[at + 1], words[at + 2]]
}

fn reprojection(words: &Words, axes: [[f32; 3]; 3]) -> Reprojection {
    let [right, up, back] = axes;
    let rows = [0, 1, 3].map(|c| {
        let column = [words[104 + c], words[108 + c], words[112 + c]];
        [dot(right, column) / words[16], dot(up, column) / words[21], -dot(back, column), words[116 + c]]
    });
    let moved = vec3(words, 68);
    Reprojection { rows, moved: dot(moved, moved).sqrt() }
}

impl Sample {
    fn decode(words: &Words, viewport: [f32; 2]) -> Option<Self> {
        if !words.iter().all(|x| x.is_finite())
            || !viewport.iter().all(|&x| x.is_finite() && x > 0.0)
            || words[16] <= 0.0
            || words[21] <= 0.0
            || words[27] != -1.0
            || words[31] != 0.0
            || words[51] != 1.0
        {
            return None;
        }
        // The buffer contains view rotation and its inverse. World-space
        // camera axes are the rows of the inverse, with backward negated.
        let axes = [vec3(words, 32), vec3(words, 36), vec3(words, 40)];
        for (i, axis) in axes.iter().enumerate() {
            for (j, other) in axes.iter().enumerate() {
                let expected = if i == j { 1.0 } else { 0.0 };
                if (dot(*axis, *other) - expected).abs() > 0.001 || (axis[j] - words[j * 4 + i]).abs() > 0.001 {
                    return None;
                }
            }
        }
        Some(Self { before: reprojection(words, axes), viewport, projection_offset: [words[24], words[25]] })
    }

    fn matches(self, render: [u32; 2], jitter: [f32; 2]) -> bool {
        // The velocity shader's projection is in clip space. FidelityFX
        // takes offsets in pixels. The two paths can use different signs.
        (0..2).all(|axis| {
            let extent = render[axis] as f32;
            let projected = self.projection_offset[axis].abs() * extent * 0.5;
            (self.viewport[axis] - extent).abs() < 0.5 && (projected - jitter[axis].abs()).abs() < 0.015
        })
    }
}

/// The velocity pass's constants at `address` (title memory), drawn with
/// `viewport`: a candidate once `list` is submitted.
pub(crate) fn record(list: &HostList, address: u64, size: u32, viewport: [f32; 2]) {
    if size != BUFFER_SIZE {
        return;
    }
    let mut bytes = [0; BUFFER_SIZE as usize];
    if !crate::host::read_into(address as *const u8, &mut bytes) {
        return;
    }
    let words: Words = std::array::from_fn(|i| f32::from_le_bytes([bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2], bytes[i * 4 + 3]]));
    let Some(sample) = Sample::decode(&words, viewport) else { return };
    list.defer_host(move || {
        let mut candidates = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
        // Keep one extra entry to mark overflow. Overflow and ambiguity
        // both leave the current upscale without a usable camera.
        if candidates.len() <= MAX_CANDIDATES && !candidates.contains(&sample) {
            candidates.push(sample);
        }
    });
}

/// The camera's movement for the upscaling of `render` and `jitter`, of the
/// lists submitted since the last call (they are all forgotten).
pub(crate) fn take_matching(render: [u32; 2], jitter: [f32; 2]) -> Option<Reprojection> {
    let mut candidates = CANDIDATES.lock().unwrap_or_else(|e| e.into_inner());
    let result = unique_match(&candidates, render, jitter);
    candidates.clear();
    result
}

fn unique_match(candidates: &[Sample], render: [u32; 2], jitter: [f32; 2]) -> Option<Reprojection> {
    if candidates.len() > MAX_CANDIDATES {
        return None;
    }
    let mut fits = candidates.iter().filter(|candidate| candidate.matches(render, jitter));
    let before = fits.next()?.before;
    fits.all(|candidate| candidate.before == before).then_some(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[rustfmt::skip]
    fn words() -> Words {
        let mut words = [0.0; 120];
        words[..16].copy_from_slice(&[
            0.0, -1.0, 0.0, 0.0,
            1.0,  0.0, 0.0, 0.0,
            0.0,  0.0, 1.0, 0.0,
            0.0,  0.0, 0.0, 1.0,
        ]);
        words[16] = 1.2;
        words[21] = 2.0;
        words[24] = -0.5 / 1920.0;
        words[25] = 0.75 / 1080.0;
        words[27] = -1.0;
        words[32..48].copy_from_slice(&[
            0.0, 1.0, 0.0, 0.0,
           -1.0, 0.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ]);
        words[48..52].copy_from_slice(&[20.0, 40.0, -10.0, 1.0]);
        words
    }

    /// The buffer of a recorded frame of the title, and points of a wall in
    /// it (pixel of 1706x960, device depth, the title's own motion there).
    #[rustfmt::skip]
    const RECORDED: Words = [
        -0.47332773, -0.06264095, 0.87865627, 0.0,
        0.8808863, -0.033528127, 0.4721388, 0.0,
        -0.0001155281, 0.99747276, 0.071049355, 0.0,
        0.0, 0.0, 0.0, 1.0,
        1.640625, 0.0, 0.0, 0.0,
        0.0, 2.9166667, 0.0, 0.0,
        0.0, 0.0, 1.5000226e-05, -1.0,
        0.0, 0.0, 0.15000226, 0.0,
        -0.47332773, 0.8808863, -0.0001155281, 0.0,
        -0.06264095, -0.033528127, 0.99747276, 0.0,
        0.87865627, 0.4721388, 0.071049355, 0.0,
        0.0, 0.0, 0.0, 1.0,
        1291.2487, -398.33093, -2.5921402, 1.0,
        -11.248601, -17.66906, 2.5921402, 0.0,
        -0.47464415, -0.06202597, 0.87798965, 0.0,
        0.8801778, -0.03358322, 0.47345456, 0.0,
        0.000119238, 0.9975095, 0.07053396, 0.0,
        0.00010154342, 0.00082624075, -0.01253013, 1.0,
        1.640625, 0.0, 0.0, 0.0,
        0.0, 2.9166667, 0.0, 0.0,
        0.0, 0.0, 1.5000226e-05, -1.0,
        0.0, 0.0, 0.15000226, 0.0,
        -0.7765533, -0.18270278, 1.31800425e-05, -0.87865627,
        1.4452041, -0.097790375, 7.0821884e-06, -0.4721388,
        -0.00018953829, 2.9092956, 1.0657564e-06, -0.071049355,
        0.0, 0.0, 0.15000226, 0.0,
        -0.77871305, -0.18090908, 1.31700435e-05, -0.87798965,
        1.4440417, -0.09795106, 7.1019253e-06, -0.47345456,
        0.00019562485, 2.9094026, 1.0580254e-06, -0.07053396,
        0.00016659466, 0.0024098689, 0.15000206, 0.01253013,
    ];
    const WALL: [([f32; 2], f32, [f32; 2]); 8] = [
        ([92.0, 44.0], 0.0515022, [6.2578125, 2.359375]),
        ([380.0, 92.0], 0.05031224, [4.5078125, 2.0410156]),
        ([876.0, 124.0], 0.056715645, [2.1132812, 2.0039062]),
        ([1124.0, 156.0], 0.060042392, [0.9082031, 1.9121094]),
        ([1564.0, 196.0], 0.06574378, [-1.2197266, 1.8242188]),
        ([1172.0, 244.0], 0.06042363, [0.6635742, 1.4892578]),
        ([1572.0, 292.0], 0.06557711, [-1.25, 1.3535156]),
        ([300.0, 396.0], 0.048407253, [4.6875, 0.54833984]),
    ];

    /// What the title says the wall's motion is, to a twentieth of a pixel
    /// (the arithmetic of the depth pass's shader, with its planes).
    #[test]
    fn a_recorded_frames_wall_moves_as_the_matrices_say() {
        let before = Sample::decode(&RECORDED, [1706.0, 960.0]).unwrap().before;
        assert!((0.012..0.013).contains(&before.moved), "{}", before.moved);
        let plane = super::super::fg_depth::planes(10000.0, 0.15, true, false);
        for (pixel, depth, told) in WALL {
            let z = plane[1] / (depth - plane[0]);
            let uv = [(pixel[0] + 0.5) / 1706.0, (pixel[1] + 0.5) / 960.0];
            let ndc = [uv[0] * 2.0 - 1.0, 1.0 - uv[1] * 2.0];
            let at = [ndc[0] * z, ndc[1] * z, z, 1.0];
            let [x, y, w] = before.rows.map(|r| r.iter().zip(at).map(|(a, b)| a * b).sum::<f32>());
            let moved = [(x / w - ndc[0]) * 0.5 * 1706.0, (ndc[1] - y / w) * 0.5 * 960.0];
            assert!((0..2).all(|i| (moved[i] - told[i]).abs() < 0.05), "{pixel:?}: {moved:?}, the title {told:?}");
        }
    }

    #[test]
    fn rejects_non_inverse_matrices() {
        let mut words = words();
        assert!(Sample::decode(&words, [1920.0, 1080.0]).is_some());
        words[4] = -1.0;
        assert!(Sample::decode(&words, [1920.0, 1080.0]).is_none());
    }

    #[test]
    fn partners_a_camera_only_with_a_matching_unambiguous_upscale() {
        let size = [1920, 1080];
        let jitter = [0.25, -0.375];
        let sample = Sample::decode(&words(), [1920.0, 1080.0]).unwrap();
        assert_eq!(unique_match(&[sample], size, jitter), Some(sample.before));
        assert_eq!(unique_match(&[sample], [2560, 1440], jitter), None);
        assert_eq!(unique_match(&[sample], size, [0.0; 2]), None);
        let mut other = sample;
        other.before.moved += 5.0;
        assert_eq!(unique_match(&[sample, other], size, jitter), None);
    }
}
