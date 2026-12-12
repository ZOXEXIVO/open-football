// The replay uses directional sunlight and ambient fill exclusively.
// Keep Bevy's material, normal map, sun and shadow calculations. Give its
// local-light loops empty ranges that the WebGL compiler can fold away.
struct ClusterableObjectIndexRanges {
    first_point_light_index_offset: u32,
    first_spot_light_index_offset: u32,
    first_rect_light_index_offset: u32,
    first_reflection_probe_index_offset: u32,
    first_irradiance_volume_index_offset: u32,
    first_decal_offset: u32,
    last_clusterable_object_index_offset: u32,
}

fn unpack_clusterable_object_index_ranges(index: u32) -> ClusterableObjectIndexRanges {
    return ClusterableObjectIndexRanges(0u, 0u, 0u, 0u, 0u, 0u, 0u);
}

fn get_clusterable_object_id(index: u32) -> u32 {
    return 0u;
}

fn view_fragment_cluster_index(coord: vec2<f32>, depth: f32, orthographic: bool) -> u32 {
    return 0u;
}

fn view_z_to_z_slice(factors: vec2<f32>, slices: u32, depth: f32, orthographic: bool) -> u32 {
    return 0u;
}

fn fragment_cluster_index(position: vec3<u32>, dimensions: vec4<u32>) -> u32 {
    return 0u;
}

fn cluster_debug_visualization(
    color: vec4<f32>,
    depth: f32,
    orthographic: bool,
    ranges: ClusterableObjectIndexRanges,
    index: u32,
) -> vec4<f32> {
    return color;
}
