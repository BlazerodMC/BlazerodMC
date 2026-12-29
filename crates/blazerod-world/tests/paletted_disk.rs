//! STO-0036: the on-disk form of paletted containers, compared with vanilla 26.4.1's
//! `PalettedContainer.pack` at each width threshold.
//!
//! The hashes come from a Java program calling the vanilla classes, with the same sequence of
//! writes: one pass with `n + 3` values, which leaves unused palette entries, then one pass with
//! `n` values.

use blazerod_world::section::Container;

/// `(distinct values, bits per index, words, FNV-1a of the palette then of the words)`.
type Case = (usize, u32, usize, u64);

const BLOCKS: &[Case] = &[
    (1, 0, 0, 0x_a8c7_f832_281a_39c5),
    (2, 4, 256, 0x_afa0_4831_8094_2844),
    (3, 4, 256, 0x_c2f7_7b59_b085_ff48),
    (4, 4, 256, 0x_bd77_3285_5805_8b55),
    (5, 4, 256, 0x_2d2b_74c7_a5bb_0844),
    (8, 4, 256, 0x_538a_02bc_6323_dd86),
    (9, 4, 256, 0x_f51e_41cc_2c51_8c0f),
    (15, 4, 256, 0x_5535_91fa_a5e2_1e5a),
    (16, 4, 256, 0x_9ded_4750_ca84_323f),
    (17, 5, 342, 0x_ba93_c7a0_7f75_a49f),
    (32, 5, 342, 0x_ae81_86cc_a5fb_ab9c),
    (33, 6, 410, 0x_51df_9378_0435_1136),
    (64, 6, 410, 0x_34b2_0295_8dd3_feda),
    (65, 7, 456, 0x_5bb3_45f4_1acf_2923),
    (128, 7, 456, 0x_01d0_0565_8cde_696a),
    (129, 8, 512, 0x_affc_cfdb_7706_f9b0),
    (253, 8, 512, 0x_1174_1049_6149_0549),
    (256, 8, 512, 0x_03e1_b3e7_fce9_3085),
    (257, 9, 586, 0x_05f2_9f53_921a_4579),
    (300, 9, 586, 0x_313e_8a25_91ba_8c8a),
    (512, 9, 586, 0x_cafa_372f_36ca_aaa8),
    (513, 10, 683, 0x_1eed_4c33_fa2f_7bfb),
    (1024, 10, 683, 0x_aaa3_41e3_e2d9_1696),
    (2048, 11, 820, 0x_af34_c46b_853c_a0a4),
    (4096, 12, 820, 0x_2a91_62a9_ebb0_5f9b),
];

const BIOMES: &[Case] = &[
    (1, 0, 0, 0x_a8c7_f832_281a_39c5),
    (2, 1, 64, 0x_68c3_51a1_9cb1_9384),
    (3, 2, 128, 0x_4b77_d144_e4c8_e5fa),
    (4, 2, 128, 0x_9627_3087_9db0_e56d),
    (5, 3, 196, 0x_e9ef_9719_9c0f_c9ab),
    (8, 3, 196, 0x_8e5f_a99f_fdb1_84ba),
    (9, 4, 256, 0x_f51e_41cc_2c51_8c0f),
    (16, 4, 256, 0x_9ded_4750_ca84_323f),
    (17, 5, 342, 0x_ba93_c7a0_7f75_a49f),
    (32, 5, 342, 0x_ae81_86cc_a5fb_ab9c),
    (33, 6, 410, 0x_51df_9378_0435_1136),
    (64, 6, 410, 0x_34b2_0295_8dd3_feda),
    (65, 7, 456, 0x_5bb3_45f4_1acf_2923),
    (128, 7, 456, 0x_01d0_0565_8cde_696a),
    (129, 8, 512, 0x_affc_cfdb_7706_f9b0),
    (253, 8, 512, 0x_1174_1049_6149_0549),
    (256, 8, 512, 0x_03e1_b3e7_fce9_3085),
    (257, 9, 586, 0x_05f2_9f53_921a_4579),
    (297, 9, 586, 0x_0c2a_3a49_9d69_caaa),
];

const NOISE_BIOMES: &[Case] = &[
    (1, 0, 0, 0x_a8c7_f832_281a_39c5),
    (2, 1, 1, 0x_08ee_98af_d46f_a4d4),
    (3, 2, 2, 0x_fd56_c97d_79fc_1772),
    (4, 2, 2, 0x_84b2_a4ce_91c9_7a1d),
    (5, 3, 4, 0x_1398_117e_5582_2117),
    (8, 3, 4, 0x_d239_72fe_250a_960f),
    (9, 4, 4, 0x_e847_c098_16d2_e85b),
    (16, 4, 4, 0x_fcb0_0655_2217_f26b),
    (17, 5, 6, 0x_5dda_0cac_8245_a92a),
    (33, 6, 7, 0x_baae_13bd_31c4_7130),
    (61, 6, 7, 0x_fa06_1b6a_7a95_02ae),
    (64, 6, 7, 0x_1cad_0c6f_8fc5_2368),
];

fn value(index: usize, distinct: usize) -> u16 {
    let index = index as u64;
    let mixed = if index < distinct as u64 {
        index
    } else {
        (index * 2_654_435_761) >> 7
    };
    (mixed % distinct as u64) as u16
}

fn fnv(hash: u64, value: u64) -> u64 {
    value.to_le_bytes().iter().fold(hash, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn check<const LEN: usize, const MIN: u8, const MAX: u8>(registry: u16, cases: &[Case]) {
    for &(distinct, bits, words, expected) in cases {
        let mut container = Container::<LEN, MIN, MAX>::new(0, registry);
        for values in [distinct + 3, distinct] {
            for index in 0..LEN {
                container.set(index, value(index, values));
            }
        }
        let (palette, data) = container.to_packed();
        let hash = palette
            .iter()
            .map(|&v| u64::from(v))
            .chain(data.iter().copied())
            .fold(0xcbf2_9ce4_8422_2325, fnv);
        assert_eq!((data.len(), hash), (words, expected), "{distinct} values");
        if bits > 0 {
            assert_eq!(LEN.div_ceil(64 / bits as usize), words);
        }
        // Reading it back yields the same entries, then rewrites them identically.
        let read = Container::<LEN, MIN, MAX>::from_packed(&palette, &data, registry).unwrap();
        assert!((0..LEN).all(|i| read.get(i) == value(i, distinct)));
        assert_eq!(read.to_packed(), (palette, data), "{distinct} values");
    }
}

#[test]
fn block_states_are_packed_like_vanilla() {
    check::<4096, 4, 8>(32_366, BLOCKS);
}

#[test]
fn biomes_are_packed_like_vanilla() {
    check::<4096, 1, 8>(300, BIOMES);
}

#[test]
fn noise_biomes_are_packed_like_vanilla() {
    check::<64, 1, 3>(300, NOISE_BIOMES);
}
