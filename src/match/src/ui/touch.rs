use crate::render::color::Color;
use crate::render::overlay::Bounds;
use glam::{Vec2, Vec3};
pub(crate) mod gesture;
use crate::ui::timeline::Timeline;
/// What the on-screen flight controls are asking of the free camera this
/// frame, in exactly the terms [`CameraFlight::steer`] already thinks in: a
/// push in the camera's own frame, and whether the pace is boosted.
///
/// Written from scratch every frame by [`FlightPad::handle_touch`], so there is
/// nothing to clear and no way for a finger that has come off to leave the
/// camera drifting. `steer` ADDS this to the keyboard's push rather than
/// choosing between them — a tablet with a keyboard attached answers both.
#[derive(Default)]
pub struct TouchDrive {
    pub push: Vec3,
    pub boost: bool,
}

/// Where the viewer's touch furniture sits on the canvas.
///
/// One description, used for three things that have to agree exactly: laying
/// the nodes out, deciding which control a finger landed on, and deciding which
/// fingers belong to the camera instead. Measured in the logical pixels a touch
/// arrives in, matching the overlay layout.
struct Layout {
    size: Vec2,
}

impl Layout {
    /// Clear of the canvas edges, and of the transport bar below.
    const MARGIN: f32 = 14.0;
    /// The stick. Big enough to find with a thumb without looking, small
    /// enough that it is not what the eye lands on when the ball is in play —
    /// this sits over a live replay, and the replay has to stay the picture.
    const RADIUS: f32 = 44.0;
    const KNOB: f32 = 17.0;
    /// The two altitude buttons, stacked at the other corner. Square rather
    /// than round so they do not read as two more sticks, and smaller than the
    /// stick because they carry one axis between them where it carries two.
    const LIFT: f32 = 34.0;
    const LIFT_GAP: f32 = 8.0;

    /// Centre of the stick. Bottom left, which is where the hand holding a
    /// phone in landscape already is.
    fn stick(&self) -> Vec2 {
        Vec2::new(
            Self::MARGIN + Self::RADIUS,
            self.size.y - Timeline::BAR_HEIGHT - Self::MARGIN - Self::RADIUS,
        )
    }

    /// One of the altitude buttons, bottom right — the other thumb.
    fn lift(&self, up: bool) -> Bounds {
        let floor = self.size.y - Timeline::BAR_HEIGHT - Self::MARGIN;
        let bottom = floor - if up { Self::LIFT + Self::LIFT_GAP } else { 0.0 };
        let right = self.size.x - Self::MARGIN;
        Bounds::new(
            right - Self::LIFT,
            bottom - Self::LIFT,
            Self::LIFT,
            Self::LIFT,
        )
    }

    /// Did this pointer land on the viewer's own furniture rather than on the
    /// open pitch?
    ///
    /// The camera gestures need this because touch has no second button to
    /// hide behind: the right button can drag the rig round without ever
    /// meaning anything to the transport bar, where one finger means both. So
    /// the bar, the stick and the two buttons are cut out of the canvas first,
    /// and what is left over turns the camera.
    ///
    /// The bar is a band across the bottom rather than a queried node, which is
    /// exactly what it is: [`Timeline::spawn`] gives it the full width and
    /// exactly [`Timeline::BAR_HEIGHT`] at the foot of a full-height column.
    ///
    /// `pad` says whether the flight furniture is on the canvas at all. It is
    /// hidden until a finger has been seen (see [`FlightPad::refresh`]), and a
    /// mouse — which asks this same question before picking a player out of the
    /// crowd — must not be blocked by two controls that are not being drawn.
    fn furniture(&self, at: Vec2, pad: bool) -> bool {
        if at.y >= self.size.y - Timeline::BAR_HEIGHT {
            return true;
        }
        pad && (at.distance(self.stick()) <= Self::RADIUS
            || self.lift(true).contains(at)
            || self.lift(false).contains(at))
    }
}

/// The camera gestures: what a finger does on the open pitch.
pub struct TouchControls;

impl TouchControls {
    /// How far apart two fingers have to be before the distance between them
    /// is worth dividing by. Two landing almost on top of each other report a
    /// separation of a pixel or two, and the ratio of one noisy pixel to the
    /// next is not a zoom, it is a lurch.
    const PINCH_FLOOR: f32 = 12.0;
}

/// The stick, its knob, and the two altitude buttons.
///
/// State and furniture in one place because they are one control: the resource
/// is which finger has hold of what, and the components are what that looks
/// like.
#[derive(Default)]
pub struct FlightPad {
    /// The finger on the stick and where it is now.
    stick: Option<(u64, Vec2)>,
    /// The finger on an altitude button, and whether it is the up one.
    lift: Option<(u64, bool)>,
}

impl FlightPad {
    /// How far the stick has to leave the middle before it asks for anything.
    /// A thumb resting on a control is not a request to fly, and without this
    /// the camera creeps for as long as the stick is touched at all.
    const DEAD: f32 = 0.14;
    /// And how far out it has to be pushed to ask for the shift key. Right on
    /// the rim, so it is somewhere a thumb arrives at deliberately.
    const RIM: f32 = 0.88;

    /// The same translucent slab the transport bar is drawn on, so the touch
    /// controls read as more of that furniture rather than as something the
    /// page has laid over the replay — and at the same weight, which is not a
    /// detail. This sits over whatever the camera happens to be pointed at:
    /// against the bright turf a light slab is legible and against a floodlit
    /// stand it disappears, so it has to be dark enough to hold either.
    const SLAB: Color = Color::srgba(0.035, 0.055, 0.085, 0.82);
    const EDGE: Color = Color::srgba(1.0, 1.0, 1.0, 0.20);
    const EDGE_LIVE: Color = Color::srgba(1.0, 1.0, 1.0, 0.40);
    const KNOB: Color = Color::srgba(1.0, 1.0, 1.0, 0.34);
    /// Blue for "this is what is moving" — the colour the bar already gives to
    /// the part of the match that has been played.
    const LIVE: Color = Color::srgba(0.29, 0.68, 0.98, 0.92);
    /// And the play button's green out at the rim, where the stick has taken
    /// the place of a shift key.
    const FAST: Color = Color::srgba(0.15, 0.72, 0.40, 0.95);
}
