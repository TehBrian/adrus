struct SkyUniform {
    inv_view_proj: mat4x4<f32>,
    sun_dir: vec4<f32>,      // xyz = direction, w = ambient level
    cam_pos: vec3<f32>,
    time: f32,
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0) var<uniform> sky: SkyUniform;

@vertex
fn vs_main(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    // Full-screen triangle covering [-1,1] NDC
    var pos = array(
        vec2(-1.0,  3.0),
        vec2(-1.0, -1.0),
        vec2( 3.0, -1.0),
    );
    return vec4(pos[vi], 1.0, 1.0);
}

// Hash for star field — deterministic but looks random
fn star_hash(dir: vec3<f32>) -> f32 {
    let v = floor(dir * 190.0);
    let h = sin(v.x * 127.1 + v.y * 311.7 + v.z * 74.7) * 43758.5453;
    return fract(h);
}

// 2D hash for clouds
fn cloud_hash2(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

// Simple 2D value noise
fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = cloud_hash2(i);
    let b = cloud_hash2(i + vec2(1.0, 0.0));
    let c = cloud_hash2(i + vec2(0.0, 1.0));
    let d = cloud_hash2(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// 2-octave FBM for clouds
fn cloud_fbm(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.6 + vnoise(p * 2.1 + vec2(5.3, 1.7)) * 0.4;
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    // Reconstruct world-space view ray from fragment position
    let ndc = vec2(
        frag_coord.x / sky.screen_size.x * 2.0 - 1.0,
        1.0 - frag_coord.y / sky.screen_size.y * 2.0,
    );
    let world_h = sky.inv_view_proj * vec4(ndc, 1.0, 1.0);
    let ray_dir = normalize(world_h.xyz / world_h.w - sky.cam_pos);

    let sun_dir = normalize(sky.sun_dir.xyz);

    // day_t: 0 = full night, 1 = full day
    let day_t = clamp(sun_dir.y * 2.5 + 0.35, 0.0, 1.0);

    // ---- Sky gradient ----
    let zenith_day   = vec3(0.08, 0.36, 0.80);
    let horizon_day  = vec3(0.52, 0.76, 0.96);
    let zenith_night = vec3(0.003, 0.003, 0.018);
    let horizon_night= vec3(0.008, 0.008, 0.038);

    let zenith  = mix(zenith_night, zenith_day, day_t);
    let horizon = mix(horizon_night, horizon_day, day_t);

    let sky_t = max(ray_dir.y, 0.0);
    var color = mix(horizon, zenith, sky_t * sky_t);

    // Below-horizon: fade to dark ground
    if ray_dir.y < 0.0 {
        let ground_t = clamp(-ray_dir.y * 4.0, 0.0, 1.0);
        color = mix(color, vec3(0.015, 0.012, 0.010), ground_t);
    }

    // ---- Sunset/sunrise glow ----
    let sun_elev = sun_dir.y;
    if abs(sun_elev) < 0.3 {
        let glow_strength = (0.3 - abs(sun_elev)) / 0.3;
        let sun_horiz = normalize(vec3(sun_dir.x, 0.0, sun_dir.z));
        let ray_horiz = normalize(vec3(ray_dir.x, 0.0, ray_dir.z));
        let az_dot = max(dot(sun_horiz, ray_horiz), 0.0);
        let horizon_factor = max(1.0 - abs(ray_dir.y) * 3.0, 0.0);
        let sunset_col = vec3(1.0, 0.38, 0.04);
        let glow = glow_strength * pow(az_dot, 4.0) * horizon_factor;
        color = mix(color, sunset_col, glow * 0.72);
    }

    // ---- Stars ----
    if day_t < 0.85 && ray_dir.y > 0.0 {
        let star_vis = 1.0 - day_t / 0.85;
        let s = star_hash(ray_dir);
        if s > 0.984 {
            let twinkle = 0.65 + 0.35 * sin(sky.time * 2.5 + s * 97.3);
            color += vec3(0.98, 0.97, 0.93) * star_vis * twinkle;
        }
    }

    // ---- Sun disc ----
    let sun_dot = dot(ray_dir, sun_dir);
    if sun_dot > 0.9997 {
        color = vec3(1.0, 0.97, 0.86);
    } else if sun_dot > 0.9985 {
        let corona = smoothstep(0.9985, 0.9997, sun_dot);
        let glow_col = mix(vec3(1.0, 0.65, 0.15), vec3(1.0, 0.95, 0.75), corona);
        color = mix(color, glow_col, corona * 0.55 * clamp(day_t * 3.0, 0.0, 1.0));
    }

    // ---- Moon disc ----
    let moon_dir = -sun_dir;
    let moon_dot = dot(ray_dir, moon_dir);
    let night_t = clamp(1.0 - day_t * 2.0, 0.0, 1.0);
    if moon_dot > 0.9994 && night_t > 0.0 {
        let moon_edge = smoothstep(0.9994, 0.9997, moon_dot);
        color = mix(color, vec3(0.88, 0.88, 0.80), moon_edge * night_t);
    }

    // ---- Cloud layer ----
    if ray_dir.y > 0.02 {
        let cloud_height = 90.0;
        let t_cloud = cloud_height / ray_dir.y;
        let hit = sky.cam_pos + ray_dir * t_cloud;
        // Drift over time
        let cpos = vec2(hit.x * 0.012 + sky.time * 0.006, hit.z * 0.012);
        let density = cloud_fbm(cpos);

        if density > 0.42 {
            let alpha = clamp((density - 0.42) / 0.38, 0.0, 1.0);
            // Shadow underside slightly on overcast days
            let lit = clamp(sun_dir.y * 2.0 + 0.6, 0.3, 1.0);
            let cloud_col = mix(
                vec3(0.62, 0.64, 0.70),   // shadowed underside
                vec3(0.96, 0.96, 0.99),   // bright tops
                lit,
            );
            color = mix(color, cloud_col, alpha * 0.88);
        }
    }

    // Horizon fog: blend air near the horizon toward the same fog color as voxels
    let fog_day_t = clamp((sky.sun_dir.w - 0.08) / 0.92, 0.0, 1.0);
    let fog_color = mix(vec3<f32>(0.008, 0.008, 0.038), vec3<f32>(0.52, 0.76, 0.96), fog_day_t);
    let sky_fog_t = smoothstep(0.2, 0.0, ray_dir.y);
    color = mix(color, fog_color, sky_fog_t);

    return vec4(color, 1.0);
}
