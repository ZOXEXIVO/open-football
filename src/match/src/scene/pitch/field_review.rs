//! Material previews and geometry checks for the runtime home surfaces.
use super::surface::{Pattern, Style, Surface};
use super::*;
#[cfg(test)]
use std::collections::HashSet;
#[cfg(test)]
use std::env::var;
#[cfg(test)]
use std::fs::create_dir_all;
#[cfg(test)]
use std::fs::write;
#[cfg(test)]
use std::path::PathBuf;

#[test]
fn stands_leave_each_others_corner_rows_clear() {
    use crate::app::config::VenueInfo;

    for capacity in [400, 9000, 42000, 90000] {
        let stadium = Stature::of(&VenueInfo {
            capacity,
            attendance: capacity,
            ..Default::default()
        });
        let banks = Stands::plan(stadium);
        let side = banks
            .iter()
            .find(|p| matches!(p.stand, Stand::Side))
            .unwrap();
        for bank in banks.iter().filter(|p| !matches!(p.stand, Stand::Side)) {
            assert!(bank.terrace.length * 0.5 < side.terrace.from);
        }
    }
}

#[test]
fn chalk_stays_on_the_recorded_pitch() {
    let mut lines = LineMesh::new(Pitch::LINE_HEIGHT, Pitch::LINE_WIDTH);
    lines.segment(
        Vec2::new(0., -Field::HALF_WIDTH),
        Vec2::new(0., Field::HALF_WIDTH),
    );
    lines.circle(Vec2::ZERO, 9.15);
    let centre = Vec2::new(Field::HALF_LENGTH - 11.0, 0.);
    let hub = lines.positions.len();
    lines.spot(centre, 0.11);
    assert_eq!(
        lines.positions[hub],
        [centre.x, Pitch::LINE_HEIGHT, centre.y]
    );
    assert!((lines.positions[0][0].abs() * 2. - Pitch::LINE_WIDTH).abs() < 1e-6);
    for ([x, height, z], uv) in lines.positions.into_iter().zip(lines.uvs) {
        assert_eq!(height, Pitch::LINE_HEIGHT);
        assert!(Vec2::from_array(uv).distance(Vec2::new(x, z) / 0.72) < 1e-5);
    }
    for kept in [0., 1.] {
        let paint = Textures::chalk(kept);
        assert!(paint.levels().len() > 1);
        assert!(
            paint
                .into_bytes()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255 && p[1] > 170)
        );
    }
}

#[test]
fn blade_mips_keep_their_mean_and_flatten_at_distance() {
    let grass = Textures::grass(Pitch::MOWN);
    let color = grass.albedo;
    let relief = grass.relief;
    assert_eq!(color.levels().len(), relief.levels().len());
    assert_eq!((color.anisotropy, relief.anisotropy), (16, 4));
    let mut offset = 0;
    let mut previous = None;
    for (level, ((base, rgb), (map, normal))) in color.levels().zip(relief.levels()).enumerate() {
        assert_eq!(base, map);
        assert_eq!(base.width, base.height);
        assert_eq!(base.bytes.start, offset);
        let side = base.width;
        let end = base.bytes.end;
        let mean = rgb
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[1]))
            .sum::<u64>() as f32
            / (side * side) as f32;
        assert!((mean - previous.unwrap_or(mean)).abs() < 3.0);
        if level == 4 {
            // At a broadcast distance the blade clusters still need to read.
            let variance = rgb
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| (f32::from(p[1]) - mean).powi(2))
                .sum::<f32>()
                / (side * side) as f32;
            assert!(
                (2.5..9.5).contains(&variance.sqrt()),
                "spread {}",
                variance.sqrt()
            );
        }
        previous = Some(mean);
        for texel in normal.as_chunks::<4>().0 {
            let v =
                Vec3::new(texel[0] as f32, texel[1] as f32, texel[2] as f32) / 127.5 - Vec3::ONE;
            assert!((v.length() - 1.).abs() < 0.016);
            if level >= 6 {
                assert!(v.z > 0.99);
            }
        }
        offset = end;
    }
    assert_eq!(offset, color.bytes());
    assert_eq!(offset, relief.bytes());
}

#[test]
fn replay_style_ids_round_trip_and_old_documents_keep_the_original_field() {
    use crate::app::config::VenueInfo;
    for id in 1..=20 {
        let venue: VenueInfo =
            serde_json::from_value(serde_json::json!({"field_style": id})).unwrap();
        assert_eq!(venue.field_style, id);
        assert_eq!(
            Surface::from_id(id).colour(),
            Surface::from_id(venue.field_style).colour()
        );
    }
    let old: VenueInfo = serde_json::from_str("{}").unwrap();
    assert_eq!(old.field_style, 0);
    let original = Sward::mow(Upkeep::at(1.0), Pitch::TURF_TILE, Sward::CELL);
    for id in [old.field_style, 21, 255] {
        let fallback = Surface::from_id(id);
        assert_eq!(fallback.colour(), Vec3::ONE);
        assert_eq!(fallback.tile(), Pitch::TURF_TILE);
        let mesh = fallback.mesh(Upkeep::at(1.0));
        assert_eq!(mesh.positions, original.positions);
        assert_eq!(mesh.colors, original.colors);
        assert_eq!(mesh.uv, original.uv);
    }
}

#[test]
fn upkeep_changes_condition_without_changing_style_or_geometry() {
    for id in 1..=20 {
        let surface = Surface::from_id(id);
        let kept = surface.mesh(Upkeep::at(1.0));
        for condition in [0.0, 0.5] {
            let worn = surface.mesh(Upkeep::at(condition));
            assert_eq!(kept.positions, worn.positions);
            assert_eq!(kept.uv, worn.uv);
            assert_ne!(kept.colors, worn.colors);
            let colours = &worn.colors;
            assert!(colours.iter().flatten().all(|c| c.is_finite() && *c > 0.0));
        }
    }
}

#[test]
fn candidate_surfaces_are_complete_and_finite() {
    let catalogue = Style::catalogue();
    assert_eq!(catalogue.len(), 20);
    assert_eq!(
        catalogue
            .iter()
            .filter(|c| c.pattern == Pattern::Plain)
            .count(),
        10
    );
    let mut ids = HashSet::new();
    for (index, candidate) in catalogue.iter().enumerate() {
        assert_eq!(
            candidate.id,
            (index + 1) as u8,
            "catalogue IDs must never be reordered"
        );
        assert!(ids.insert(candidate.id));
        assert!(matches!(
            candidate.pattern,
            Pattern::Plain | Pattern::Transverse | Pattern::Longitudinal
        ));
        assert_eq!(candidate.bands == 0, candidate.pattern == Pattern::Plain);
        assert_eq!(
            candidate.contrast == 0.0,
            candidate.pattern == Pattern::Plain
        );
        let mesh = Surface::from_id(index as u8 + 1).mesh(Upkeep::at(1.0));
        mesh.validate().unwrap();
        let positions = &mesh.positions;
        let count = positions.len();
        for channel in [
            positions.as_flattened(),
            mesh.normals.as_flattened(),
            mesh.uv.as_flattened(),
            mesh.colors.as_flattened(),
            mesh.tangents.as_flattened(),
        ] {
            assert!(
                channel.len() >= 2 * count && channel.iter().all(|x| x.is_finite()),
                "{} {}",
                candidate.id,
                candidate.name
            );
        }
        let indices = mesh.indices.as_ref().expect("field indices").to_vec();
        let mut area = 0.0;
        for triangle in indices.as_chunks::<3>().0 {
            let [a, b, c] = [
                positions[triangle[0] as usize],
                positions[triangle[1] as usize],
                positions[triangle[2] as usize],
            ]
            .map(Vec3::from);
            let normal = (b - a).cross(c - a);
            assert!(normal.y > 0.0, "{} has inverted triangles", candidate.id);
            area += normal.y as f64 * 0.5;
        }
        assert!((area - (Field::LENGTH * Field::WIDTH) as f64).abs() < 0.05);
        assert!(
            positions
                .iter()
                .all(|p| p[0].abs() <= Field::HALF_LENGTH + 0.0001
                    && p[2].abs() <= Field::HALF_WIDTH + 0.0001)
        );
    }
}

#[test]
#[ignore = "writes field review images; requires MATCH_FIELD_REVIEW"]
fn dump_field_candidates() {
    let directory = PathBuf::from(var("MATCH_FIELD_REVIEW").expect("set MATCH_FIELD_REVIEW"));
    create_dir_all(&directory).unwrap();
    let grass = Textures::grass(Pitch::MOWN);
    let render = |id: &str, mesh: &SurfaceMesh| {
        let (width, height, pixels) = super::tests::overhead(
            mesh,
            &grass,
            Vec2::new(-Field::HALF_LENGTH, -Field::HALF_WIDTH),
            Vec2::new(Field::HALF_LENGTH, Field::HALF_WIDTH),
            1260,
            5,
        );
        assert!(
            pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "{id}: uncovered pixels"
        );
        write(directory.join(format!("{id}.rgba")), pixels).unwrap();
        println!("{id}: {width}x{height}");
    };
    render(
        "00",
        &Sward::mow(Upkeep::at(1.0), Pitch::TURF_TILE, Sward::CELL),
    );
    for candidate in Style::catalogue() {
        render(
            &format!("{:02}", candidate.id),
            &candidate.mesh(Upkeep::at(1.0), Sward::CELL),
        );
    }
}

#[test]
fn desktop_grass_retains_the_recorded_boundary_and_extra_detail() {
    for id in [0, 1, 7, 11] {
        let surface = Surface::from_id(id);
        let upkeep = Upkeep::at(1.);
        let small = surface.for_tier(Tier::PostProcessed).mesh(upkeep);
        let detailed = surface.for_tier(Tier::Multisampled).mesh(upkeep);
        assert!(detailed.positions.len() > 3 * small.positions.len());
        let positions = &detailed.positions;
        let indices = detailed.indices.as_ref().expect("field indices").to_vec();
        let mut area = 0.0;
        for face in indices.as_chunks::<3>().0 {
            let [a, b, c] = face.map(|i| Vec3::from(positions[i as usize]));
            let cross = (b - a).cross(c - a);
            assert!(cross.y > 0.);
            area += cross.y as f64 * 0.5;
        }
        assert!((area - (Field::LENGTH * Field::WIDTH) as f64).abs() < 0.05);
        assert!(
            positions
                .iter()
                .all(|p| p[0].abs() <= Field::HALF_LENGTH + 0.0001
                    && p[1] == 0.
                    && p[2].abs() <= Field::HALF_WIDTH + 0.0001)
        );
    }
}
