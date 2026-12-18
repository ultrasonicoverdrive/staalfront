//! Linear light without floats: an sRGB value's linear intensity from a table, and back. The engine
//! averages mips and blends in linear light (`sf_render` texture downsample), so the far colour of a
//! tile, and the mix of several tiles, are measured that way here too.

use sf_fx_gen::image::Image;

/// The linear intensity of each sRGB value, 0..=65535 (the sRGB transfer function, rounded; made
/// once with the standard formula and pinned by a test against known values).
#[rustfmt::skip]
pub const SRGB_TO_LINEAR: [u16; 256] = [
    0, 20, 40, 60, 80, 99, 119, 139, 159, 179, 199, 219, 241, 264, 288, 313,
    340, 367, 396, 427, 458, 491, 526, 562, 599, 637, 677, 718, 761, 805, 851, 898,
    947, 997, 1048, 1101, 1156, 1212, 1270, 1330, 1391, 1453, 1517, 1583, 1651, 1720, 1790, 1863,
    1937, 2013, 2090, 2170, 2250, 2333, 2418, 2504, 2592, 2681, 2773, 2866, 2961, 3058, 3157, 3258,
    3360, 3464, 3570, 3678, 3788, 3900, 4014, 4129, 4247, 4366, 4488, 4611, 4736, 4864, 4993, 5124,
    5257, 5392, 5530, 5669, 5810, 5953, 6099, 6246, 6395, 6547, 6700, 6856, 7014, 7174, 7335, 7500,
    7666, 7834, 8004, 8177, 8352, 8528, 8708, 8889, 9072, 9258, 9445, 9635, 9828, 10022, 10219, 10417,
    10619, 10822, 11028, 11235, 11446, 11658, 11873, 12090, 12309, 12530, 12754, 12980, 13209, 13440, 13673, 13909,
    14146, 14387, 14629, 14874, 15122, 15371, 15623, 15878, 16135, 16394, 16656, 16920, 17187, 17456, 17727, 18001,
    18277, 18556, 18837, 19121, 19407, 19696, 19987, 20281, 20577, 20876, 21177, 21481, 21787, 22096, 22407, 22721,
    23038, 23357, 23678, 24002, 24329, 24658, 24990, 25325, 25662, 26001, 26344, 26688, 27036, 27386, 27739, 28094,
    28452, 28813, 29176, 29542, 29911, 30282, 30656, 31033, 31412, 31794, 32179, 32567, 32957, 33350, 33745, 34143,
    34544, 34948, 35355, 35764, 36176, 36591, 37008, 37429, 37852, 38278, 38706, 39138, 39572, 40009, 40449, 40891,
    41337, 41785, 42236, 42690, 43147, 43606, 44069, 44534, 45002, 45473, 45947, 46423, 46903, 47385, 47871, 48359,
    48850, 49344, 49841, 50341, 50844, 51349, 51858, 52369, 52884, 53401, 53921, 54445, 54971, 55500, 56032, 56567,
    57105, 57646, 58190, 58737, 59287, 59840, 60396, 60955, 61517, 62082, 62650, 63221, 63795, 64372, 64952, 65535,
];

/// Linear intensity of an sRGB value, 0..=65535.
pub fn to_linear(v: u8) -> u32 {
    u32::from(SRGB_TO_LINEAR[usize::from(v)])
}

/// The sRGB value whose linear intensity is nearest to `lin` (0..=65535).
pub fn to_srgb(lin: u32) -> u8 {
    let i = SRGB_TO_LINEAR.partition_point(|&t| u32::from(t) < lin);
    if i == 0 {
        return 0;
    }
    if i >= 256 {
        return 255;
    }
    let (lo, hi) = (
        u32::from(SRGB_TO_LINEAR[i - 1]),
        u32::from(SRGB_TO_LINEAR[i]),
    );
    if lin - lo <= hi - lin {
        (i - 1) as u8
    } else {
        i as u8
    }
}

/// The mean colour of an image's RGB in linear light, written back as sRGB: the colour the engine
/// shows for the tile past its detail range (the last mips).
pub fn far_mean(img: &Image) -> [u8; 3] {
    let mut sum = [0u64; 3];
    for t in img.rgba.chunks_exact(4) {
        for k in 0..3 {
            sum[k] += u64::from(to_linear(t[k]));
        }
    }
    let n = (img.rgba.len() / 4).max(1) as u64;
    [0, 1, 2].map(|k| to_srgb(((sum[k] + n / 2) / n) as u32))
}

/// An image shrunk by `f` in each direction with box filtering in linear light (RGB; alpha
/// arithmetic): one mip level as the engine makes it. `f` must divide both sides.
pub fn downscale_linear(img: &Image, f: u32) -> Image {
    let (w, h) = (img.w / f, img.h / f);
    let n = u64::from(f * f);
    let mut out = Image::new(w, h, [0; 4]);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0u64; 4];
            for dy in 0..f {
                for dx in 0..f {
                    let p = img.get(x * f + dx, y * f + dy);
                    for k in 0..3 {
                        sum[k] += u64::from(to_linear(p[k]));
                    }
                    sum[3] += u64::from(p[3]);
                }
            }
            let c = [0, 1, 2].map(|k| to_srgb(((sum[k] + n / 2) / n) as u32));
            out.set(x, y, [c[0], c[1], c[2], ((sum[3] + n / 2) / n) as u8]);
        }
    }
    out
}
