use super::*;

fn ghost(index: u32, stage: Stage) -> Ghost {
    Ghost {
        id: EntityId::new(index, 2),
        kind: Kind(0x0102),
        owner: PlayerId(1),
        anchor: Cell::new(0x0a0b_0c0d, 7),
        width: 3,
        height: 2,
        pos: Vec2::new(Fx::from_raw(-5), Fx::from_raw(0x1234)),
        facing: Facing::new(200),
        stage,
        // Above one byte (WP13.1g).
        shape: 0x0109,
    }
}

fn state() -> HostState {
    HostState {
        ghosts: vec![ghost(4, Stage::Damaged), ghost(11, Stage::Heavy)],
        camera: CameraState {
            focus: (300.25, -0.5),
            zoom: 0.375,
        },
    }
}

#[test]
fn the_host_state_reads_back_as_it_was_written() {
    let s = state();
    assert_eq!(decode(&encode(&s)), Ok(s));
    let empty = HostState {
        ghosts: Vec::new(),
        camera: CameraState {
            focus: (0.0, 0.0),
            zoom: 1.0,
        },
    };
    assert_eq!(decode(&encode(&empty)), Ok(empty));
}

/// The layout, byte for byte: a renumbering of the stages or a moved field changes every save file.
#[test]
fn the_layout_and_the_stage_codes_are_pinned() {
    assert_eq!(
        [
            stage_code(Stage::Intact),
            stage_code(Stage::Damaged),
            stage_code(Stage::Heavy)
        ],
        [0, 1, 2]
    );
    let one = HostState {
        ghosts: vec![ghost(4, Stage::Heavy)],
        camera: CameraState {
            focus: (1.0, 2.0),
            zoom: 0.5,
        },
    };
    let mut want = vec![1, 0, 0, 0];
    want.extend_from_slice(&[4, 0, 0, 0, 2, 0, 0, 0]); // id
    want.extend_from_slice(&[0x02, 0x01]); // kind
    want.push(1); // owner
    want.extend_from_slice(&[0x0d, 0x0c, 0x0b, 0x0a, 7, 0, 0, 0]); // anchor
    want.extend_from_slice(&[3, 2]); // footprint
    want.extend_from_slice(&(-5i64).to_le_bytes());
    want.extend_from_slice(&0x1234i64.to_le_bytes());
    want.extend_from_slice(&[200, 2, 0x09, 0x01]); // facing, stage, shape
    want.extend_from_slice(&1.0f64.to_bits().to_le_bytes());
    want.extend_from_slice(&2.0f64.to_bits().to_le_bytes());
    want.extend_from_slice(&0.5f64.to_bits().to_le_bytes());
    assert_eq!(encode(&one), want);
    assert_eq!(GHOST_BYTES, 41);
}

/// Every cut and every changed byte is refused or read, never a panic; a cut is always refused.
#[test]
fn cuts_and_changed_bytes_are_refused_without_a_panic() {
    let bytes = encode(&state());
    for n in 0..bytes.len() {
        assert!(decode(&bytes[..n]).is_err(), "cut at {n}");
    }
    for i in 0..bytes.len() {
        for bit in 0..8 {
            let mut b = bytes.clone();
            b[i] ^= 1 << bit;
            let _ = decode(&b);
        }
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(
        decode(&longer),
        Err(SaveFileError::Malformed("bytes after the camera"))
    );
}

#[test]
fn what_cannot_be_a_host_state_is_refused() {
    let mut s = state();
    s.ghosts.swap(0, 1);
    assert_eq!(
        decode(&encode(&s)),
        Err(SaveFileError::Malformed(
            "the ghosts are not ascending by id"
        ))
    );
    let mut s = state();
    s.ghosts[1].id = s.ghosts[0].id;
    assert!(decode(&encode(&s)).is_err(), "two records of one id");
    let mut b = encode(&state());
    b[4 + 38] = 3;
    assert_eq!(
        decode(&b),
        Err(SaveFileError::Malformed("an unknown ghost stage"))
    );
    for (focus, zoom, what) in [
        ((f64::NAN, 0.0), 0.5, "the camera focus is not a number"),
        (
            (0.0, f64::INFINITY),
            0.5,
            "the camera focus is not a number",
        ),
        ((0.0, 0.0), 1.5, "the camera zoom is not 0 to 1"),
        ((0.0, 0.0), f64::NAN, "the camera zoom is not 0 to 1"),
    ] {
        let s = HostState {
            ghosts: Vec::new(),
            camera: CameraState { focus, zoom },
        };
        assert_eq!(decode(&encode(&s)), Err(SaveFileError::Malformed(what)));
    }
}

/// WP13.1h: section `H` as the game writes it, cut at every byte and with every single bit flipped, is
/// refused or read back, never a panic; a read-back camera is finite with a zoom in 0..=1.
#[test]
fn every_cut_and_flip_of_the_host_state_is_refused_or_reads_back() {
    let bytes = encode(&state());
    let check = |b: &[u8]| {
        if let Ok(s) = decode(b) {
            assert!(s.camera.focus.0.is_finite() && s.camera.focus.1.is_finite());
            assert!((0.0..=1.0).contains(&s.camera.zoom));
        }
    };
    for n in 0..bytes.len() {
        assert!(decode(&bytes[..n]).is_err(), "cut at {n}");
    }
    for i in 0..bytes.len() {
        for bit in 0..8 {
            let mut b = bytes.clone();
            b[i] ^= 1 << bit;
            check(&b);
        }
    }
}
