//! Material previews and geometry checks for the runtime home surfaces.
use super::surface::{Pattern, Style, Surface};
use super::*;

impl Pitch {
    /// Charge the same grid used by the selected desktop or handheld tier.
    pub(crate) fn sample_turf(stature: Stature, tier: Tier) -> Mesh {
        Surface::from_id(0).for_tier(tier).mesh(Upkeep::of(stature))
    }
}

#[test]
fn stands_leave_each_others_corner_rows_clear() {
    use crate::app::config::VenueInfo;

    for capacity in [400, 9000, 42000, 90000] {
        let stadium = Stature::of(&VenueInfo {
            capacity,
            attendance: capacity,
            ..default()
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
        assert!(paint.texture_descriptor.mip_level_count > 1);
        assert!(
            paint
                .data
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255 && p[1] > 170)
        );
    }
}

#[test]
fn blade_mips_keep_their_mean_and_flatten_at_distance() {
    let mut images = Assets::<Image>::default();
    let turf = Textures::turf(&mut images, Pitch::MOWN);
    let color = images.get(&turf.albedo).unwrap();
    let relief = images.get(&turf.relief).unwrap();
    assert_eq!(
        color.texture_descriptor.size,
        relief.texture_descriptor.size
    );
    let levels = relief.texture_descriptor.mip_level_count;
    assert_eq!(color.texture_descriptor.mip_level_count, levels);
    let mut offset = 0;
    let mut previous = None;
    for level in 0..levels {
        let side = color.width() >> level;
        let end = offset + (side * side * 4) as usize;
        let rgb = &color.data.as_ref().unwrap()[offset..end];
        let normal = &relief.data.as_ref().unwrap()[offset..end];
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
    assert_eq!(offset, color.data.as_ref().unwrap().len());
    assert_eq!(offset, relief.data.as_ref().unwrap().len());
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
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_COLOR,
            Mesh::ATTRIBUTE_UV_0,
        ] {
            assert_eq!(mesh.attribute(attribute), original.attribute(attribute));
        }
    }
}

#[test]
fn upkeep_changes_condition_without_changing_style_or_geometry() {
    use bevy::mesh::VertexAttributeValues;
    for id in 1..=20 {
        let surface = Surface::from_id(id);
        let kept = surface.mesh(Upkeep::at(1.0));
        for condition in [0.0, 0.5] {
            let worn = surface.mesh(Upkeep::at(condition));
            assert_eq!(
                kept.attribute(Mesh::ATTRIBUTE_POSITION),
                worn.attribute(Mesh::ATTRIBUTE_POSITION)
            );
            assert_eq!(
                kept.attribute(Mesh::ATTRIBUTE_UV_0),
                worn.attribute(Mesh::ATTRIBUTE_UV_0)
            );
            assert_ne!(
                kept.attribute(Mesh::ATTRIBUTE_COLOR),
                worn.attribute(Mesh::ATTRIBUTE_COLOR)
            );
            let Some(VertexAttributeValues::Float32x4(colours)) =
                worn.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!()
            };
            assert!(colours.iter().flatten().all(|c| c.is_finite() && *c > 0.0));
        }
    }
}

#[test]
fn candidate_surfaces_are_complete_and_finite() {
    use bevy::mesh::VertexAttributeValues;
    let catalogue = Style::catalogue();
    assert_eq!(catalogue.len(), 20);
    assert_eq!(
        catalogue
            .iter()
            .filter(|c| c.pattern == Pattern::Plain)
            .count(),
        10
    );
    let mut ids = std::collections::HashSet::new();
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
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_NORMAL,
            Mesh::ATTRIBUTE_UV_0,
            Mesh::ATTRIBUTE_COLOR,
            Mesh::ATTRIBUTE_TANGENT,
        ] {
            let finite = match mesh.attribute(attribute).unwrap() {
                VertexAttributeValues::Float32x2(v) => v.iter().flatten().all(|x| x.is_finite()),
                VertexAttributeValues::Float32x3(v) => v.iter().flatten().all(|x| x.is_finite()),
                VertexAttributeValues::Float32x4(v) => v.iter().flatten().all(|x| x.is_finite()),
                _ => panic!("unexpected attribute"),
            };
            assert!(finite, "{} {}", candidate.id, candidate.name);
        }
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!()
        };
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
    let directory = std::path::PathBuf::from(
        std::env::var("MATCH_FIELD_REVIEW").expect("set MATCH_FIELD_REVIEW"),
    );
    std::fs::create_dir_all(&directory).unwrap();
    let mut images = Assets::<Image>::default();
    let grass = Textures::turf(&mut images, Pitch::MOWN);
    let render = |id: &str, mesh: &Mesh| {
        let (width, height, pixels) = super::tests::overhead(
            mesh,
            &images,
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
        std::fs::write(directory.join(format!("{id}.rgba")), pixels).unwrap();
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
    use bevy::mesh::VertexAttributeValues;
    for id in [0, 1, 7, 11] {
        let surface = Surface::from_id(id);
        let upkeep = Upkeep::at(1.);
        let small = surface.for_tier(Tier::PostProcessed).mesh(upkeep);
        let detailed = surface.for_tier(Tier::Multisampled).mesh(upkeep);
        assert!(detailed.count_vertices() > 3 * small.count_vertices());
        let Some(VertexAttributeValues::Float32x3(positions)) =
            detailed.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        let Some(Indices::U32(indices)) = detailed.indices() else {
            panic!()
        };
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
