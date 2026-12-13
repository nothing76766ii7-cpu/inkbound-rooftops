// Inkbound Rooftops — v2.0 Sketchbook Cel + Roof Tiling + Contact AO + Ink Outlines
// + Speed-Edge Distortion + Dimensional Rift Shader (aligned with reference video)

struct CameraUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // x = rift_intensity [0..1], y = speed_factor [0..1], z = reduced_flashes (0/1), w = outline_width
    fx_params: vec4<f32>,
    // Sky rgb/daylight, fog rgb/near, sun xyz/fog distance, season tint rgb.
    env_sky: vec4<f32>,
    env_fog: vec4<f32>,
    env_sun: vec4<f32>,
    env_tint: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniform;

struct ShadowUniform { light_view_proj: mat4x4<f32>, };
@group(0) @binding(1) var<uniform> shadow: ShadowUniform;
@group(0) @binding(2) var shadow_map: texture_depth_2d;
@group(0) @binding(3) var shadow_sampler: sampler_comparison;
@group(0) @binding(4) var materials: texture_2d<f32>;
@group(0) @binding(5) var material_sampler: sampler;

fn atlas_detail(world: vec3<f32>, normal: vec3<f32>, index: f32) -> vec3<f32> {
    // World-aligned UVs allow arbitrary sliced walls and roofs to retain their texture.
    var projected = world.xz;
    if abs(normal.y) < 0.52 {
        if abs(normal.x) > abs(normal.z) { projected = world.zy; }
        else { projected = world.xy; }
    }
    let quadrant = vec2<f32>(f32(u32(index) % 2u), f32(u32(index) / 2u)) * 0.5;
    let uv = quadrant + vec2<f32>(0.004) + fract(projected * 0.105) * 0.492;
    return textureSampleLevel(materials, material_sampler, uv, 0.0).rgb;
}

fn sun_visibility(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    if camera.camera_pos.w < 0.5 { return 1.0; }
    let clip = shadow.light_view_proj * vec4<f32>(world, 1.0);
    if clip.w <= 0.0 { return 1.0; }
    let uv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, -clip.y / clip.w * 0.5 + 0.5);
    let depth = clip.z / clip.w;
    if uv.x <= 0.005 || uv.x >= 0.995 || uv.y <= 0.005 || uv.y >= 0.995 || depth <= 0.0 || depth >= 1.0 {
        return 1.0;
    }
    let sun_dir = normalize(camera.env_sun.xyz);
    let bias = max(0.0012, 0.0030 * (1.0 - dot(normal, sun_dir)));
    let texel = 1.0 / 1024.0;
    var lit = 0.0;
    for (var x: i32 = -1; x <= 1; x = x + 1) {
        for (var y: i32 = -1; y <= 1; y = y + 1) {
            lit += textureSampleCompareLevel(shadow_map, shadow_sampler,
                uv + vec2<f32>(f32(x), f32(y)) * texel, depth - bias);
        }
    }
    return 0.23 + 0.77 * (lit / 9.0);
}

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) material: f32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) @interpolate(flat) material: f32,
};

// Fill and ink outline must move together at the edges during a dash.
fn project_world(position: vec3<f32>) -> vec4<f32> {
    var clip = camera.view_proj * vec4<f32>(position, 1.0);

    // Subtle speed-edge radial stretch (like the "After" reference clip) when sprinting/dashing
    let speed = camera.fx_params.y;
    if (speed > 0.05 && clip.w > 0.01) {
        let ndc = clip.xy / clip.w;
        let radial = dot(ndc, ndc);
        let stretch = 1.0 + speed * 0.065 * clamp(radial - 0.25, 0.0, 1.0);
        clip.x = clip.x * stretch;
        clip.y = clip.y * stretch;
    }

    return clip;
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.world_pos = in.position;
    out.world_normal = normalize(in.normal);
    out.color = in.color;
    out.material = in.material;
    var projected = project_world(in.position);
    if (in.material == -2.0) {
        projected.z = projected.w * 0.999999;
    }
    out.clip_position = projected;
    return out;
}

@vertex
fn vs_outline(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    let dist = length(in.position - camera.camera_pos.xyz);
    // Clean, depth-stabilized charcoal ink contour (avoids heavy black noise in distance)
    let width = camera.fx_params.w * clamp(0.009 + dist * 0.0007, 0.009, 0.048);
    let extruded = in.position + normalize(in.normal) * width;
    out.world_pos = extruded;
    out.world_normal = normalize(in.normal);
    out.color = vec4<f32>(0.145, 0.149, 0.169, 1.0); // Charcoal ink #25262B
    out.material = -1.0;
    out.clip_position = project_world(extruded);
    return out;
}

// Seamless panoramic ridges and wind-scrolled cloud banks in view space.
fn valley_sky(ray: vec3<f32>) -> vec3<f32> {
    let day = camera.env_sky.w;
    let sun = dot(ray, normalize(camera.env_sun.xyz));
    let amber = 1.0 - smoothstep(0.0, 0.43, abs(day - 0.52));
    let haze = mix(camera.env_fog.rgb, vec3<f32>(1.0,0.46,0.25), amber * 0.62);
    let zenith = mix(vec3<f32>(0.016,0.018,0.092), vec3<f32>(0.043,0.37,0.90), day);
    var sky = mix(haze, zenith, smoothstep(-0.09,0.75,ray.y));
    // Fixed stars on a spherical grid and a cutout pearl moon.
    let night = 1.0 - smoothstep(0.17,0.48,day);
    let grid = ray*108.0;
    let star_id = fract(sin(dot(floor(grid),vec3<f32>(17.3,39.8,12.5)))*18791.6);
    let star = (1.0-smoothstep(0.05,0.18,length(fract(grid)-vec3<f32>(0.5))))*step(0.88,star_id);
    let luna = normalize(vec3<f32>(-0.38,0.61,-0.71));
    let disc = smoothstep(0.9966,0.9971,dot(ray,luna));
    let shade_disc = smoothstep(0.9965,0.9972,dot(ray,normalize(luna+vec3<f32>(0.045,0.023,0.0))));
    sky += vec3<f32>(0.74,0.92,1.0)*night*(star + disc*(1.0-shade_disc)
        + 0.18*pow(max(0.0,dot(ray,luna)),88.0));
    let wind = camera.env_tint.w * 0.032;
    let uv = ray.xz / max(0.14, ray.y + 0.08) + vec2<f32>(wind,0.0);
    let billow = sin(uv.x*2.1 + sin(uv.y*3.3)) + cos(uv.y*2.8)
        + 0.45*sin(uv.x*5.7 + uv.y*4.2) + 0.18*cos(uv.y*10.9-uv.x*9.0);
    let cloud = smoothstep(0.64,0.76,billow) * smoothstep(0.02,0.27,ray.y);
    let silver = mix(vec3<f32>(0.59,0.74,0.97), vec3<f32>(1.0,0.97,0.90),
        smoothstep(0.81,1.10,billow + ray.y*0.52));
    sky = mix(sky, silver * (0.06+0.94*day), cloud * 0.94);
    sky += vec3<f32>(1.0,0.73,0.34) * day * (1.0-cloud*0.76)
        * (0.42*pow(max(0.0,sun), 24.0) + smoothstep(0.997,0.998,sun));
    let v = ray.xz;
    let crags = abs(sin(18.0*v.x + 6.0*v.y)) + 0.42*abs(sin(39.0*v.y-25.0*v.x));
    let high = 0.34 + 0.088*sin(8.0*v.y+5.0*v.x) - 0.12*crags;
    let low = 0.105 + 0.046*cos(12.0*v.x-7.0*v.y) + 0.025*crags;
    let snow = smoothstep(0.29,0.30,ray.y+0.033*sin(v.x*53.0));
    let ridge = mix(vec3<f32>(0.25,0.43,0.68),vec3<f32>(0.92,0.93,1.0),snow);
    sky = mix(sky,mix(haze,ridge*day,0.55),1.0-smoothstep(high,high+0.004,ray.y));
    sky = mix(sky,mix(haze,vec3<f32>(0.09,0.38,0.45)*day,0.71),
        1.0-smoothstep(low,low+0.004,ray.y));
    return mix(sky,haze,smoothstep(0.02,0.32,-ray.y));
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let stroke = dot(in.world_pos, vec3<f32>(3.7, 4.8, -3.1));
    let footprint = fwidth(stroke);
    if (in.material == -2.0) {
        return vec4<f32>(valley_sky(normalize(in.world_pos-camera.camera_pos.xyz)),1.0);
    }
    let sun_dir = normalize(camera.env_sun.xyz);
    let n = normalize(in.world_normal);
    let ndotl = dot(n, sun_dir);

    // 3-tone painterly sketchbook lighting + subtle warm roof bounce from below
    var shade: f32 = 0.86;
    if (ndotl > 0.32) {
        shade = 1.04;
    } else if (ndotl < -0.10) {
        shade = 0.71;
    }

    var base_rgb = in.color.rgb;
    if (in.material == -3.0) {
        let p = in.world_pos.xz;
        let meadow_tone = sin(p.x*0.47+sin(p.y*0.31)) + 0.7*cos(p.y*0.73-p.x*0.21);
        let grass = mix(vec3<f32>(0.16,0.53,0.21),vec3<f32>(0.51,0.78,0.17),
            smoothstep(-0.74,0.55,meadow_tone));
        let bend = vec2<f32>(sin(p.y*0.082+sin(p.y*0.037)),cos(p.x*0.077+sin(p.x*0.055)));
        let lane = abs(fract((p + 2.5*bend)/48.0)-vec2<f32>(0.5))*48.0;
        let road = 1.0-smoothstep(2.1,2.35,min(lane.x,lane.y)+0.23*meadow_tone);
        let hill = smoothstep(0.15,2.8,in.world_pos.y);
        let upland = mix(grass,vec3<f32>(0.67,0.79,0.26),hill*0.5);
        let frost = smoothstep(197.0,275.0,-p.y+meadow_tone*6.0);
        let leaves = smoothstep(213.0,280.0,p.y+meadow_tone*7.0);
        let meadow = mix(mix(upland,vec3<f32>(0.78,0.89,0.96),frost),
            vec3<f32>(0.77,0.42,0.12),leaves*0.66);
        base_rgb = mix(meadow,vec3<f32>(0.85,0.67,0.39),road);
    }
    if in.material >= 0.0 {
        let tex = atlas_detail(in.world_pos, n, in.material);
        // Preserve authored material palette while giving the walls visible stone grain.
        base_rgb *= mix(vec3<f32>(0.65), tex * 1.45, 0.74);
    }

    // Procedural terracotta roof-tile ribbing on warm orange roofs (breaks up flat planes)
    let is_orange_roof = base_rgb.r > 0.78 && base_rgb.g > 0.35 && base_rgb.g < 0.62 && base_rgb.b < 0.35;
    if (is_orange_roof) {
        let tile_u = fract(in.world_pos.x * 0.85 + in.world_pos.z * 0.85);
        let tile_v = fract(in.world_pos.y * 1.45 + in.world_pos.z * 0.55);
        let groove = select(1.0, 0.87, tile_u < 0.09 || tile_v < 0.10);
        base_rgb = base_rgb * groove;
    } else if (base_rgb.r > 0.80 && base_rgb.g > 0.80 && base_rgb.b > 0.78) {
        // Subtle sketchbook plaster tonal variation & vertical contact AO near roof/ground seams
        let plaster_band = 0.96 + 0.04 * sin(in.world_pos.x * 0.6 + in.world_pos.z * 0.45);
        let height_ao = clamp(0.84 + (in.world_pos.y / 28.0) * 0.18, 0.84, 1.02);
        base_rgb = base_rgb * plaster_band * height_ao;
    }

    // Subtle warm terracotta bounce on shadowed vertical walls
    let bounce = vec3<f32>(0.96, 0.72, 0.56) * max(-n.y * 0.10, 0.0);
    var rgb = base_rgb * camera.env_tint.rgb * shade + bounce;
    // Sun shadows shade cut halves, walls and rooftops with a 3x3 soft PCF kernel.
    let visibility = sun_visibility(in.world_pos, n);
    let key = visibility * smoothstep(0.04, 0.12, ndotl);
    rgb *= mix(vec3<f32>(0.56,0.67,0.90),vec3<f32>(1.06,1.0,0.90),key);

    // World-space pencil strokes. Fade before the lines become subpixel.
    let pencil = 1.0 - smoothstep(0.035, 0.115 + footprint, abs(fract(stroke) - 0.5));
    let shadow = 1.0 - visibility * smoothstep(-0.24, 0.32, ndotl);
    let detail = 1.0 - smoothstep(0.12, 0.48, footprint);
    let surface = select(0.0, 1.0, in.material >= 0.0);
    rgb *= 1.0 - 0.18 * shadow * pencil * detail * surface;

    // Warm grazing light on sunlit ridges, cool reflected sky on shaded walls.
    let eye_delta = camera.camera_pos.xyz - in.world_pos;
    let facing = abs(dot(n, eye_delta)) / max(length(eye_delta), 0.001);
    let edge = 1.0 - smoothstep(0.04, 0.42, facing);
    rgb += surface * (vec3<f32>(0.17, 0.085, 0.026) * edge * (1.0 - shadow)
        + vec3<f32>(0.016, 0.032, 0.055) * shadow * (1.0 - abs(n.y)));

    // V8: directional skylight and warm horizon bounce. A continuous diffuse
    // contribution between toon bands prevents the pure-white flat-card look.
    let sky_fill = max(n.y, 0.0) * 0.09;
    let warm_bounce = max(-n.y, 0.0) * 0.055;
    rgb = rgb * (0.92 + sky_fill) + vec3<f32>(0.32, 0.18, 0.10) * warm_bounce;
    // Low-amplitude material grain gives plaster/stone visual depth without
    // texture fetches, important on memory-limited Android devices.
    if camera.camera_pos.w >= 0.5 {
        let grain = fract(sin(dot(floor(in.world_pos.xz * 4.0), vec2<f32>(12.9898, 78.233))) * 43758.5453);
        rgb = rgb * (0.974 + grain * 0.026);
    }

    // Day-night illumination: at midnight cool moonlight replaces harsh diffuse.
    let day = camera.env_sky.w;
    rgb = rgb * (0.24 + 0.76 * day) + vec3<f32>(0.025, 0.045, 0.095) * (1.0-day);
    if (in.material == 3.0 && abs(n.y) < 0.4) {
        let pane = fract(vec2<f32>(in.world_pos.x+in.world_pos.z,in.world_pos.y)*vec2<f32>(2.2,1.45));
        let frame = smoothstep(0.05,0.11,min(pane.x,pane.y));
        rgb += vec3<f32>(1.0,0.47,0.13)*frame*(1.0-day)*0.87;
    }
    let fog_color = camera.env_fog.rgb;
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog_factor = clamp((dist - camera.env_fog.w) / max(camera.env_sun.w, 1.0), 0.0, 0.92);
    rgb = mix(rgb, fog_color, fog_factor);

    // Dramatic dimensional slash rift illusion (respects reduced_flashes)
    let rift = camera.fx_params.x;
    let reduced_flashes = camera.fx_params.z;
    if (rift > 0.01 && reduced_flashes < 0.5) {
        let diag = in.clip_position.x * 0.0014 - in.clip_position.y * 0.0030;
        let band = abs(fract(diag) - 0.5);
        if (band < 0.040 * rift) {
            rgb = mix(vec3<f32>(0.145, 0.149, 0.169), vec3<f32>(0.957, 0.482, 0.220), rift);
        } else {
            let luma = dot(rgb, vec3<f32>(0.299, 0.587, 0.114));
            rgb = mix(rgb, vec3<f32>(luma), rift * 0.42);
        }
    }

    return vec4<f32>(rgb, in.color.a);
}

@fragment
fn fs_outline(in: VertexOutput) -> @location(0) vec4<f32> {
    let fog_color = camera.env_fog.rgb;
    let dist = length(in.world_pos - camera.camera_pos.xyz);
    let fog_factor = clamp((dist - camera.env_fog.w) / max(camera.env_sun.w, 1.0), 0.0, 0.94);
    let ink = in.color.rgb * (0.27 + camera.env_sky.w * 0.73);
    let rgb = mix(ink, fog_color, fog_factor);
    return vec4<f32>(rgb, 1.0);
}
