#[cfg(test)]
mod tests {
    use super::*;

    use rune::{Color, Cx, Env, Runtime, TextStyle, col, text};

    use crate::theme::theme;

    struct S {
        tilt: TiltState,
    }

    /// The demo's card content: eyebrow, title, description.
    fn content() -> El {
        col()
            .gap(6.0)
            .child(
                text("Premium")
                    .font(TextStyle::new(12.0, 500.0))
                    .color(Color::srgba(0x737373FF)),
            )
            .child(text("Tilt me").font(TextStyle::new(24.0, 500.0)))
            .child(
                text("Move your cursor across the card to see 3D tilt + glare.")
                    .font(TextStyle::new(13.0, 400.0)),
            )
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        // The window is larger than the card so the tests can leave it.
        col().child(
            tilt_card(&s.tilt, content(), &theme(false))
                .w(280.0)
                .h(200.0),
        )
    }

    fn info(rt: &Runtime<S>, key: &str) -> rune::ElementInfo {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
    }

    fn drive(rt: &mut Runtime<S>, frames: usize) {
        for _ in 0..frames {
            rt.frame(1.0 / 120.0);
        }
    }

    /// beUI's `rx = (0.5 − py) × max`, in radians with each edge leaning
    /// half the range: pointer at (252, 28) on the 280 × 200 card leans
    /// rotateX by 0.36 × 6° and rotateY by 0.40 × 6°.
    const RX_TARGET: f32 = 0.36 * 6.0_f32.to_radians();
    const RY_TARGET: f32 = 0.40 * 6.0_f32.to_radians();

    #[test]
    fn the_card_rests_flat_with_the_glare_parked_centred() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        let card = rt.presented_pose("card").unwrap();
        assert!(card.rotate_x().abs() < 1e-4, "resting rotate_x");
        assert!(card.rotate_y().abs() < 1e-4, "resting rotate_y");

        // The seed publishes during frame 0's layout — one more frame paints it.
        drive(&mut rt, 2);

        // The layout lane seeded the glare at the card's centre: the disc
        // (laid at the card's origin, 400 × 400) carries the offset
        // (140 − 200, 100 − 200), so its centre lands on (140, 100).
        let glare = info(&rt, "card.glare");
        assert!(
            (glare.rect[0] + 60.0).abs() < 0.5,
            "glare x {:?}",
            glare.rect
        );
        assert!(
            (glare.rect[1] + 100.0).abs() < 0.5,
            "glare y {:?}",
            glare.rect
        );
        assert!((glare.rect[2] - 400.0).abs() < 0.5);
        assert!((glare.rect[3] - 400.0).abs() < 0.5);
    }

    #[test]
    fn the_pointer_tilts_the_card_through_the_mouse_spring() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        rt.frame(1.0 / 120.0);

        // The follow is a spring, not an instant landing: mid-flight the
        // angles sit strictly between flat and the target.
        let card = rt.presented_pose("card").unwrap();
        assert!(
            card.rotate_x() > 1e-4 && card.rotate_x() < RX_TARGET,
            "rotate_x mid-spring {}",
            card.rotate_x()
        );
        assert!(
            card.rotate_y() > 1e-4 && card.rotate_y() < RY_TARGET,
            "rotate_y mid-spring {}",
            card.rotate_y()
        );

        // 2 s settles the 0.24 s follow spring onto beUI's exact targets.
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        assert!(
            (card.rotate_x() - RX_TARGET).abs() < 1e-3,
            "rotate_x settled {}",
            card.rotate_x()
        );
        assert!(
            (card.rotate_y() - RY_TARGET).abs() < 1e-3,
            "rotate_y settled {}",
            card.rotate_y()
        );

        // The glare tracks the pointer: the disc's centre rides (252, 28).
        // The card itself is tilted at the target, so the presented bbox is
        // the perspective-projected one — the centre is exact to a few
        // points, the side foreshortened by the small lean (the glare sits
        // inside the tilt layer, as beUI's does).
        let glare = info(&rt, "card.glare");
        let cx = glare.rect[0] + glare.rect[2] * 0.5;
        let cy = glare.rect[1] + glare.rect[3] * 0.5;
        assert!((cx - 252.0).abs() < 4.0, "glare centre x {cx}");
        assert!((cy - 28.0).abs() < 4.0, "glare centre y {cy}");
    }

    #[test]
    fn leaving_springs_the_card_flat_and_the_glare_stays_put() {
        let s = S {
            tilt: TiltState::new("card"),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let settled = rt.presented_pose("card").unwrap();
        assert!((settled.rotate_x() - RX_TARGET).abs() < 1e-3);
        assert!((settled.rotate_y() - RY_TARGET).abs() < 1e-3);

        // Pointer leaves the card (still inside the window): beUI's
        // onMouseLeave resets rx/ry, and the springs carry it back flat.
        rt.pointer_move(320.0, 240.0);
        rt.frame(1.0 / 120.0);
        let leaving = rt.presented_pose("card").unwrap();
        assert!(leaving.rotate_x() < RX_TARGET - 1e-4, "rotate_x returning");
        assert!(leaving.rotate_y() < RY_TARGET - 1e-4, "rotate_y returning");
        drive(&mut rt, 240);
        let flat = rt.presented_pose("card").unwrap();
        assert!(
            flat.rotate_x().abs() < 1e-3,
            "rotate_x flat {}",
            flat.rotate_x()
        );
        assert!(
            flat.rotate_y().abs() < 1e-3,
            "rotate_y flat {}",
            flat.rotate_y()
        );

        // The glare is frozen at the last pointer position — beUI resets
        // rx/ry only, verbatim.
        let glare = info(&rt, "card.glare");
        assert!(
            (glare.rect[0] - 52.0).abs() < 0.5,
            "glare x frozen {:?}",
            glare.rect
        );
        assert!(
            (glare.rect[1] + 172.0).abs() < 0.5,
            "glare y frozen {:?}",
            glare.rect
        );
    }

    #[test]
    fn the_max_knob_scales_the_lean() {
        let s = S {
            tilt: TiltState::new("card").max(24.0),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        // max 24 doubles both leans.
        assert!(
            (card.rotate_x() - 2.0 * RX_TARGET).abs() < 2e-3,
            "rotate_x {}",
            card.rotate_x()
        );
        assert!(
            (card.rotate_y() - 2.0 * RY_TARGET).abs() < 2e-3,
            "rotate_y {}",
            card.rotate_y()
        );
    }

    #[test]
    fn reduce_motion_freezes_the_tilt_and_drops_the_glare() {
        let s = S {
            tilt: TiltState::new("card").reduce_motion(true),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        assert!(
            rt.elements()
                .into_iter()
                .all(|e| e.key.as_deref() != Some("card.glare")),
            "reduced motion drops the glare"
        );

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 60);
        let card = rt.presented_pose("card").unwrap();
        assert!(
            card.rotate_x().abs() < 1e-4,
            "tilt frozen {}",
            card.rotate_x()
        );
        assert!(
            card.rotate_y().abs() < 1e-4,
            "tilt frozen {}",
            card.rotate_y()
        );
    }

    #[test]
    fn glare_off_keeps_the_tilt_but_drops_the_disc() {
        let s = S {
            tilt: TiltState::new("card").glare(false),
        };
        let mut rt = Runtime::new(s, view, (360.0, 280.0), Env::new(true, 1.0));
        rt.frame(0.0);

        assert!(
            rt.elements()
                .into_iter()
                .all(|e| e.key.as_deref() != Some("card.glare")),
            "glare(false) drops the disc"
        );

        rt.pointer_move(252.0, 28.0);
        drive(&mut rt, 240);
        let card = rt.presented_pose("card").unwrap();
        assert!((card.rotate_x() - RX_TARGET).abs() < 1e-3);
        assert!((card.rotate_y() - RY_TARGET).abs() < 1e-3);
    }
}
