//! Material previews and geometry checks for the runtime home surfaces.
use super::surface::{Style, Surface};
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
    let mesh = lines.build();
    mesh.validate().unwrap();
    assert!(mesh.positions.iter().all(|p| p[1] == Pitch::LINE_HEIGHT));
    assert!(mesh.colors[hub..].iter().all(|edge| *edge == [0.; 4]));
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
fn each_touchline_interpolates_across_the_full_paint_width() {
    for sign in [-1., 1.] {
        let x = sign * Field::HALF_LENGTH;
        let z = sign * Field::HALF_WIDTH;
        let mut line = LineMesh::new(Pitch::LINE_HEIGHT, Pitch::LINE_WIDTH);
        line.segment(Vec2::new(x, z), Vec2::new(-x, z));
        let mesh = line.build();
        assert_eq!(mesh.colors.len(), 4);
        mesh.validate().unwrap();
        for (i, edge) in mesh.colors.iter().enumerate() {
            let side = if i % 2 == 0 { -1. } else { 1. };
            assert_eq!(edge[2], -sign * side);
            assert_eq!(edge[3], side * 2. / Pitch::LINE_WIDTH);
            assert!(edge[1] > 0.);
            assert_eq!(mesh.positions[i][2], z + edge[2] * Pitch::LINE_WIDTH * 0.5);
        }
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
    let target = [Pitch::MOWN.red, Pitch::MOWN.green, Pitch::MOWN.blue];
    for (level, ((base, rgb), (map, normal))) in color.levels().zip(relief.levels()).enumerate() {
        assert_eq!(base, map);
        assert_eq!(base.width, base.height);
        assert_eq!(base.bytes.start, offset);
        let side = base.width;
        let end = base.bytes.end;
        let pixels = rgb.as_chunks::<4>().0;
        let mut mean = [0.; 3];
        for channel in 0..3 {
            mean[channel] = pixels.iter().map(|p| u64::from(p[channel])).sum::<u64>() as f32
                / (side * side) as f32;
            assert!((mean[channel] - target[channel] * 255.).abs() < 0.6);
        }
        if level == 4 {
            // At a broadcast distance the blade clusters still need to read.
            let variance = rgb
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| (f32::from(p[1]) - mean[1]).powi(2))
                .sum::<f32>()
                / (side * side) as f32;
            assert!(
                (2.5..9.5).contains(&variance.sqrt()),
                "spread {}",
                variance.sqrt()
            );
        }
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
    for tier in [Tier::PostProcessed, Tier::Multisampled] {
        let original = Surface::from_id(0).for_tier(tier).mesh(Upkeep::at(1.));
        for id in [old.field_style, 21, 255] {
            let fallback = Surface::from_id(id).for_tier(tier);
            assert_eq!(fallback.colour(), Vec3::ONE);
            assert_eq!(fallback.tile(), Pitch::TURF_TILE);
            let mesh = fallback.mesh(Upkeep::at(1.0));
            assert_eq!(mesh.positions, original.positions);
            assert_eq!(mesh.colors, original.colors);
            assert_eq!(mesh.uv, original.uv);
        }
    }
}

#[test]
fn passes_share_straight_edges_from_touchline_to_touchline() {
    for id in 0..=20 {
        let count = if id == 0 {
            15
        } else {
            Style::catalogue()[id as usize - 1].bands.max(1)
        };
        for (tier, condition) in [(Tier::PostProcessed, 0.), (Tier::Multisampled, 1.)] {
            let mesh = Surface::from_id(id)
                .for_tier(tier)
                .mesh(Upkeep::at(condition));
            let points = &mesh.positions;
            let size = points.len() / count;
            assert_eq!(size * count, points.len());
            let columns = points.iter().take_while(|p| p[0] == points[0][0]).count();
            assert!(columns > 100 && size.is_multiple_of(columns), "field {id}");
            for (band, pass) in points.chunks_exact(size).enumerate() {
                let left = pass[0][0];
                let right = pass[size - 1][0];
                let nominal = Field::LENGTH / count as f32;
                assert!((left + Field::HALF_LENGTH - nominal * band as f32).abs() < 0.00002);
                assert!((right - left - nominal).abs() < 0.00002);
                if band > 0 {
                    let start = band * size;
                    assert_eq!(&pass[..columns], &points[start - columns..start]);
                    assert_eq!(
                        &mesh.normals[start..start + columns],
                        &mesh.normals[start - columns..start]
                    );
                    assert_eq!(
                        &mesh.colors[start..start + columns],
                        &mesh.colors[start - columns..start]
                    );
                }
                let mut last = f32::NEG_INFINITY;
                for (i, row) in pass.chunks_exact(columns).enumerate() {
                    let x = row[0][0];
                    assert!(x > last && row.iter().all(|p| p[0] == x));
                    assert_eq!(row[0][2], -Field::HALF_WIDTH);
                    assert_eq!(row[columns - 1][2], Field::HALF_WIDTH);
                    let begin = band * size + i * columns;
                    let sign = if band % 2 == 0 { 1. } else { -1. };
                    let [tilt, _, lean] = mesh.normals[begin];
                    assert_eq!(tilt, 0.);
                    if count == 1 || i == 0 || begin + columns == (band + 1) * size {
                        assert_eq!(lean, 0.);
                    } else {
                        assert!(lean * sign > 0.);
                    }
                    for j in begin + 1..begin + columns {
                        assert_eq!(mesh.tangents[j][3], -sign);
                        assert!((mesh.uv[j][1] - mesh.uv[j - 1][1]) * sign > 0.);
                    }
                    last = x;
                }
            }
        }
    }
}

#[test]
fn upkeep_changes_condition_without_changing_style_or_geometry() {
    for tier in [Tier::PostProcessed, Tier::Multisampled] {
        for id in 0..=20 {
            let surface = Surface::from_id(id).for_tier(tier);
            let cover = |mesh: &SurfaceMesh| {
                let mut least = [1.0_f32; 2];
                for ([x, _, _], c) in mesh.positions.iter().zip(&mesh.colors) {
                    assert!(c[..3].iter().all(|v| v.is_finite() && *v > 0.));
                    assert!((0.0..=1.0).contains(&c[3]));
                    let end = usize::from(*x > 0.);
                    least[end] = least[end].min(c[3]);
                }
                least
            };
            let mut last = surface.mesh(Upkeep::at(1.));
            assert!(
                cover(&last).iter().all(|&v| v > 0. && v < 0.8),
                "field {id}"
            );
            for condition in [0.5, 0.] {
                let mesh = surface.mesh(Upkeep::at(condition));
                assert_eq!(last.positions, mesh.positions);
                assert_eq!(last.normals, mesh.normals);
                assert_eq!(last.tangents, mesh.tangents);
                assert_eq!(last.uv, mesh.uv);
                assert_eq!(
                    last.indices.as_ref().unwrap().to_vec(),
                    mesh.indices.as_ref().unwrap().to_vec()
                );
                let least = cover(&mesh);
                assert!(
                    mesh.colors
                        .iter()
                        .zip(&last.colors)
                        .all(|(c, old)| c[3] <= old[3])
                );
                if condition == 0. {
                    assert_eq!(least, [0., 0.], "field {id}");
                }
                last = mesh;
            }
        }
    }
    let apron = Sward::rough(Upkeep::at(0.), Vec2::new(320., 260.), Pitch::TURF_TILE);
    assert!(apron.colors.iter().all(|c| c[3] == 1.));
}

#[test]
fn candidate_surfaces_are_complete_and_finite() {
    let catalogue = Style::catalogue();
    assert_eq!(catalogue.len(), 20);
    let mut ids = HashSet::new();
    let mut seeds = HashSet::from([Surface::from_id(0).seed()]);
    for (index, candidate) in catalogue.iter().enumerate() {
        assert_eq!(
            candidate.id,
            (index + 1) as u8,
            "catalogue IDs must never be reordered"
        );
        assert!(ids.insert(candidate.id));
        assert!(seeds.insert(Surface::from_id(candidate.id).seed()));
        let surface = Surface::from_id(candidate.id);
        assert_eq!(surface.sheen(Upkeep::at(0.)), 0.);
        let plain = candidate.id > 10;
        assert_eq!(candidate.bands == 0, plain);
        assert_ne!(candidate.bands, 1);
        assert_eq!(candidate.contrast == 0.0, plain);
        assert_eq!(surface.sheen(Upkeep::at(1.)) == 0., plain);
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
        let (width, height, pixels, cover) = super::tests::overhead(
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
        // Full white is intact turf. Interpolate the actual vertex channel
        // so this image also shows what survives the mesh spacing.
        let mut mask = format!("P5\n{width} {height}\n255\n").into_bytes();
        mask.extend(cover);
        write(directory.join(format!("{id}-cover.pgm")), mask).unwrap();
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
    for (name, kept) in [("medium", 0.5), ("low", 0.)] {
        for id in [0, 11] {
            let surface = Surface::from_id(id).for_tier(Tier::Multisampled);
            render(&format!("{id:02}-{name}"), &surface.mesh(Upkeep::at(kept)));
        }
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
