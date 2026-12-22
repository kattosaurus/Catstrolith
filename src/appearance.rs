use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Duration, Utc};
use iced::widget::image;
use serde::{Deserialize, Serialize};

pub const DEFAULT_YAW: f32 = -0.45;
pub const DEFAULT_PITCH: f32 = 0.14;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedSkin {
    pub id: String,
    pub name: String,
    /// Filename relative to `skins_dir()`.
    pub file: String,
    /// `"classic"` or `"slim"`.
    #[serde(default = "default_variant")]
    pub variant: String,
    #[serde(default)]
    pub added_at: String,
    #[serde(default)]
    pub url: Option<String>,
}

fn default_variant() -> String {
    "classic".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceData {
    pub skins: Vec<SavedSkin>,
    pub active_skin_id: Option<String>,
    /// Keyed by account UUID (for Microsoft) or lowercase name (for Offline).
    pub name_history: HashMap<String, Vec<String>>,
    /// ISO-8601 timestamp of the last known name change, keyed by account key.
    pub last_name_change: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct ProfileSkinInfo {
    pub skin_url: Option<String>,
    pub variant: String,
    pub png_bytes: Option<Vec<u8>>,
    pub current_name: String,
}

#[derive(Debug, Clone)]
pub struct NameChangeStatus {
    pub allowed: bool,
    pub changed_at: Option<String>,
}

pub fn skins_dir() -> PathBuf {
    crate::data_dir().join("skins")
}

pub fn load_appearance() -> AppearanceData {
    std::fs::read(crate::data_dir().join("appearance.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_appearance(data: &AppearanceData) {
    crate::save_json("appearance.json", data);
}

pub fn account_key(account: &crate::Account) -> String {
    account
        .uuid
        .clone()
        .unwrap_or_else(|| account.name.to_lowercase())
}

/// Returns how many whole days remain in the 30-day name-change cooldown, if locked.
pub fn name_change_days_remaining(last_changed_iso: &str) -> Option<i64> {
    let parsed = DateTime::parse_from_rfc3339(last_changed_iso).ok()?;
    let unlock_at = parsed.with_timezone(&Utc) + Duration::days(30);
    let remaining = unlock_at - Utc::now();
    if remaining.num_seconds() > 0 {
        Some((remaining.num_hours() + 23) / 24)
    } else {
        None
    }
}

pub fn format_unlock_date(last_changed_iso: &str) -> Option<String> {
    let parsed = DateTime::parse_from_rfc3339(last_changed_iso).ok()?;
    let unlock_at = parsed.with_timezone(&Utc) + Duration::days(30);
    Some(unlock_at.format("%b %d, %Y").to_string())
}

pub fn detect_slim_variant(img: &::image::RgbaImage) -> String {
    if img.height() < 64 || img.width() < 64 {
        return "classic".into();
    }
    // In a 64x64 slim skin, the rightmost column of the right arm's front face (x=54..56, y=20..32) is transparent.
    let mut transparent = 0;
    let mut total = 0;
    for y in 20..32 {
        for x in 54..56 {
            total += 1;
            if img.get_pixel(x, y)[3] == 0 {
                transparent += 1;
            }
        }
    }
    if transparent == total {
        "slim".into()
    } else {
        "classic".into()
    }
}

pub fn save_skin_bytes(
    bytes: &[u8],
    display_name: String,
    variant_hint: Option<&str>,
    url: Option<String>,
) -> Result<(SavedSkin, Vec<u8>), String> {
    let decoded = ::image::load_from_memory(bytes)
        .map_err(|e| format!("Could not read skin image: {e}"))?
        .to_rgba8();
    let (w, h) = decoded.dimensions();
    if !((w == 64 && h == 64) || (w == 64 && h == 32)) {
        return Err(format!(
            "Minecraft skins must be 64x64 or 64x32 PNG files (got {w}x{h})."
        ));
    }

    let variant = variant_hint
        .map(|v| v.to_lowercase())
        .filter(|v| v == "classic" || v == "slim")
        .unwrap_or_else(|| detect_slim_variant(&decoded));

    let dir = skins_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let id = format!("skin_{}", Utc::now().timestamp_millis());
    let file = format!("{id}.png");
    let path = dir.join(&file);

    let mut png_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    decoded
        .write_to(&mut cursor, ::image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    std::fs::write(&path, &png_bytes).map_err(|e| e.to_string())?;

    let skin = SavedSkin {
        id,
        name: display_name,
        file,
        variant,
        added_at: Utc::now().to_rfc3339(),
        url,
    };
    Ok((skin, png_bytes))
}

pub fn load_skin_bytes(skin: &SavedSkin) -> Option<Vec<u8>> {
    std::fs::read(skins_dir().join(&skin.file)).ok()
}

pub fn pick_skin_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a Minecraft skin (64x64 PNG)")
        .add_filter("PNG skin", &["png"])
        .pick_file()
}

// ---------------------------------------------------------------------------
// Mojang / Microsoft skin & name APIs
// ---------------------------------------------------------------------------

pub async fn fetch_profile_skin(token: String) -> Result<ProfileSkinInfo, String> {
    let client = reqwest::Client::new();
    let response = client
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!("Could not load profile (HTTP {}).", response.status()));
    }
    let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    let current_name = body["name"].as_str().unwrap_or("").to_string();
    let active_skin = body["skins"].as_array().and_then(|skins| {
        skins
            .iter()
            .find(|s| s["state"].as_str() == Some("ACTIVE"))
            .or_else(|| skins.first())
    });
    let skin_url = active_skin
        .and_then(|s| s["url"].as_str())
        .map(str::to_string);
    let variant = active_skin
        .and_then(|s| s["variant"].as_str())
        .map(|v| {
            if v.eq_ignore_ascii_case("SLIM") {
                "slim".to_string()
            } else {
                "classic".to_string()
            }
        })
        .unwrap_or_else(|| "classic".to_string());

    let png_bytes = if let Some(ref url) = skin_url {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => {
                resp.bytes().await.ok().map(|b| b.to_vec())
            }
            _ => None,
        }
    } else {
        None
    };

    Ok(ProfileSkinInfo {
        skin_url,
        variant,
        png_bytes,
        current_name,
    })
}

pub async fn fetch_name_change_status(token: String) -> Result<NameChangeStatus, String> {
    let client = reqwest::Client::new();
    let response = client
        .get("https://api.minecraftservices.com/minecraft/profile/namechange")
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "Could not check name change status (HTTP {}).",
            response.status()
        ));
    }
    let body: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
    Ok(NameChangeStatus {
        allowed: body["nameChangeAllowed"].as_bool().unwrap_or(true),
        changed_at: body["changedAt"].as_str().map(str::to_string),
    })
}

pub async fn upload_skin_to_mojang(
    token: String,
    png_bytes: Vec<u8>,
    variant: String,
) -> Result<(), String> {
    let boundary = format!("----CatstrolithSkin{}", Utc::now().timestamp_millis());
    let mut body = Vec::new();
    let variant_field = if variant.eq_ignore_ascii_case("slim") {
        "slim"
    } else {
        "classic"
    };
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant_field}\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(&png_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

    let client = reqwest::Client::new();
    let response = client
        .post("https://api.minecraftservices.com/minecraft/profile/skins")
        .bearer_auth(&token)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err(format!("Could not upload skin (HTTP {status}): {detail}"));
    }
    Ok(())
}

pub async fn change_minecraft_name(token: String, new_name: String) -> Result<(), String> {
    let encoded = new_name.trim();
    if encoded.is_empty() {
        return Err("Enter a username.".into());
    }
    let client = reqwest::Client::new();
    let response = client
        .put(format!(
            "https://api.minecraftservices.com/minecraft/profile/name/{encoded}"
        ))
        .bearer_auth(&token)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    match response.status().as_u16() {
        200..=299 => Ok(()),
        400 => Err("That username is invalid (3–16 letters, numbers, or underscores).".into()),
        403 => Err("That username is already taken or unavailable.".into()),
        429 => Err("Too many requests. Please wait a moment and try again.".into()),
        code => Err(format!("Could not change username (HTTP {code}).")),
    }
}

// ---------------------------------------------------------------------------
// 3D Software Rasterizer for Minecraft Skins
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct SkinTexture {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
    pub is_slim: bool,
}

impl SkinTexture {
    pub fn from_png_bytes(bytes: &[u8], slim_override: Option<bool>) -> Option<Self> {
        let decoded = ::image::load_from_memory(bytes).ok()?.to_rgba8();
        let (width, height) = decoded.dimensions();
        if width < 64 || height < 32 {
            return None;
        }
        let is_slim = slim_override.unwrap_or_else(|| detect_slim_variant(&decoded) == "slim");
        let pixels = decoded.pixels().map(|p| p.0).collect();
        Some(Self {
            width,
            height,
            pixels,
            is_slim,
        })
    }

    /// Clean built-in classic Steve fallback skin so previews are never blank.
    pub fn default_steve() -> Self {
        let width = 64;
        let height = 64;
        let mut pixels = vec![[0u8, 0, 0, 0]; (width * height) as usize];

        let mut fill_rect = |x0: u32, y0: u32, w: u32, h: u32, c: [u8; 4]| {
            for y in y0..(y0 + h) {
                for x in x0..(x0 + w) {
                    if x < width && y < height {
                        pixels[(y * width + x) as usize] = c;
                    }
                }
            }
        };

        let skin = [201, 146, 114, 255];
        let skin_dark = [166, 115, 86, 255];
        let hair = [63, 42, 26, 255];
        let shirt = [0, 175, 175, 255];
        let shirt_dark = [0, 140, 142, 255];
        let pants = [59, 64, 150, 255];
        let pants_dark = [44, 48, 120, 255];
        let shoe = [92, 92, 98, 255];
        let eye_white = [245, 245, 245, 255];
        let eye_blue = [74, 65, 165, 255];
        let mouth = [125, 76, 56, 255];

        // Head
        fill_rect(8, 0, 8, 8, hair); // top
        fill_rect(16, 0, 8, 8, skin_dark); // bottom
        fill_rect(0, 8, 8, 8, skin); // right
        fill_rect(0, 8, 8, 2, hair);
        fill_rect(8, 8, 8, 8, skin); // front
        fill_rect(8, 8, 8, 2, hair);
        fill_rect(8, 10, 1, 1, hair);
        fill_rect(15, 10, 1, 1, hair);
        fill_rect(9, 12, 1, 1, eye_white);
        fill_rect(10, 12, 1, 1, eye_blue);
        fill_rect(13, 12, 1, 1, eye_blue);
        fill_rect(14, 12, 1, 1, eye_white);
        fill_rect(11, 13, 2, 1, skin_dark);
        fill_rect(10, 14, 4, 1, mouth);
        fill_rect(16, 8, 8, 8, skin); // left
        fill_rect(16, 8, 8, 2, hair);
        fill_rect(24, 8, 8, 8, hair); // back

        // Torso
        fill_rect(20, 16, 8, 4, shirt_dark); // top
        fill_rect(28, 16, 8, 4, shirt_dark); // bottom
        fill_rect(16, 20, 4, 12, shirt_dark); // right
        fill_rect(20, 20, 8, 12, shirt); // front
        fill_rect(22, 20, 4, 2, skin); // collar
        fill_rect(28, 20, 4, 12, shirt_dark); // left
        fill_rect(32, 20, 8, 12, shirt); // back

        // Right arm (and left arm mirrored)
        for &(ox, oy) in &[(40, 16), (32, 48)] {
            fill_rect(ox + 4, oy, 4, 4, shirt_dark);
            fill_rect(ox + 8, oy, 4, 4, skin_dark);
            fill_rect(ox, oy + 4, 4, 4, shirt_dark);
            fill_rect(ox + 4, oy + 4, 4, 4, shirt);
            fill_rect(ox + 8, oy + 4, 4, 4, shirt_dark);
            fill_rect(ox + 12, oy + 4, 4, 4, shirt);
            fill_rect(ox, oy + 8, 4, 8, skin_dark);
            fill_rect(ox + 4, oy + 8, 4, 8, skin);
            fill_rect(ox + 8, oy + 8, 4, 8, skin_dark);
            fill_rect(ox + 12, oy + 8, 4, 8, skin);
        }

        // Right leg (and left leg)
        for &(ox, oy) in &[(0, 16), (16, 48)] {
            fill_rect(ox + 4, oy, 4, 4, pants_dark);
            fill_rect(ox + 8, oy, 4, 4, shoe);
            fill_rect(ox, oy + 4, 4, 10, pants_dark);
            fill_rect(ox + 4, oy + 4, 4, 10, pants);
            fill_rect(ox + 8, oy + 4, 4, 10, pants_dark);
            fill_rect(ox + 12, oy + 4, 4, 10, pants);
            fill_rect(ox, oy + 14, 16, 2, shoe);
        }

        Self {
            width,
            height,
            pixels,
            is_slim: false,
        }
    }

    fn is_legacy(&self) -> bool {
        self.height < 64
    }

    fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        let x = (u.floor() as i32).clamp(0, self.width as i32 - 1) as u32;
        let y = (v.floor() as i32).clamp(0, self.height as i32 - 1) as u32;
        self.pixels[(y * self.width + x) as usize]
    }
}

#[derive(Clone, Copy)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    fn rotate(self, yaw: f32, pitch: f32) -> Self {
        // Rotate around Y (yaw)
        let (sy, cy) = yaw.sin_cos();
        let x1 = self.x * cy + self.z * sy;
        let z1 = -self.x * sy + self.z * cy;
        let y1 = self.y;
        // Rotate around X (pitch)
        let (sp, cp) = pitch.sin_cos();
        let y2 = y1 * cp - z1 * sp;
        let z2 = y1 * sp + z1 * cp;
        Self::new(x1, y2, z2)
    }

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }

    fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    fn normalize(self) -> Self {
        let len = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if len > 1e-6 {
            Self::new(self.x / len, self.y / len, self.z / len)
        } else {
            self
        }
    }
}

#[derive(Clone, Copy)]
struct UvRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    mirror_x: bool,
}

impl UvRect {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w,
            h,
            mirror_x: false,
        }
    }

    const fn mirrored(mut self) -> Self {
        self.mirror_x = true;
        self
    }

    fn uv(&self, s: f32, t: f32) -> (f32, f32) {
        let ss = if self.mirror_x { 1.0 - s } else { s };
        (self.x + ss * self.w, self.y + t * self.h)
    }
}

/// Renders a 3D Minecraft character preview into an `iced::widget::image::Handle`.
pub fn render_skin_3d(
    skin: &SkinTexture,
    out_w: u32,
    out_h: u32,
    yaw: f32,
    pitch: f32,
) -> image::Handle {
    let mut color_buf = vec![0u8; (out_w * out_h * 4) as usize];
    let mut z_buf = vec![f32::NEG_INFINITY; (out_w * out_h) as usize];

    // Projection setup: character spans y in [-16, 16] (height 32), centered at origin.
    let scale = (out_h as f32 * 0.82) / 33.5;
    let cam_dist = 64.0;
    let cx = out_w as f32 * 0.5;
    let cy = out_h as f32 * 0.485;

    // Soft shadow ellipse under the feet
    let shadow_cx = cx;
    let shadow_cy = out_h as f32 * 0.92;
    let shadow_rx = scale * 9.5;
    let shadow_ry = scale * 2.4;
    let sy0 = (shadow_cy - shadow_ry).floor().max(0.0) as u32;
    let sy1 = (shadow_cy + shadow_ry).ceil().min(out_h as f32 - 1.0) as u32;
    let sx0 = (shadow_cx - shadow_rx).floor().max(0.0) as u32;
    let sx1 = (shadow_cx + shadow_rx).ceil().min(out_w as f32 - 1.0) as u32;
    for py in sy0..=sy1 {
        for px in sx0..=sx1 {
            let dx = (px as f32 - shadow_cx) / shadow_rx;
            let dy = (py as f32 - shadow_cy) / shadow_ry;
            let d2 = dx * dx + dy * dy;
            if d2 < 1.0 {
                let a = ((1.0 - d2) * 85.0) as u8;
                let idx = ((py * out_w + px) * 4) as usize;
                color_buf[idx + 3] = a;
            }
        }
    }

    let light_dir = Vec3::new(0.35, 0.55, 0.76).normalize();

    let mut draw_quad = |verts: [Vec3; 4], uv: UvRect, overlay: bool| {
        let rv = [
            verts[0].rotate(yaw, pitch),
            verts[1].rotate(yaw, pitch),
            verts[2].rotate(yaw, pitch),
            verts[3].rotate(yaw, pitch),
        ];
        let e1 = rv[1].sub(rv[0]);
        let e2 = rv[3].sub(rv[0]);
        let normal = e2.cross(e1).normalize();
        // Cull back faces (normals pointing away from camera along -Z).
        if normal.z <= 0.0 {
            return;
        }
        let shade = 0.72 + 0.28 * normal.dot(light_dir).max(0.0);

        let project = |v: Vec3| -> (f32, f32, f32) {
            let p = cam_dist / (cam_dist - v.z).max(8.0);
            (cx + v.x * scale * p, cy - v.y * scale * p, v.z)
        };
        let p = [project(rv[0]), project(rv[1]), project(rv[2]), project(rv[3])];

        // Sub-divide quad into two triangles: (0,1,2) and (0,2,3)
        let uvs = [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        for &(i0, i1, i2) in &[(0usize, 1usize, 2usize), (0, 2, 3)] {
            let (x0, y0, z0) = p[i0];
            let (x1, y1, z1) = p[i1];
            let (x2, y2, z2) = p[i2];
            let (s0, t0) = uvs[i0];
            let (s1, t1) = uvs[i1];
            let (s2, t2) = uvs[i2];

            let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
            if denom.abs() < 1e-4 {
                continue;
            }
            let min_x = x0.min(x1).min(x2).floor().max(0.0) as u32;
            let max_x = x0.max(x1).max(x2).ceil().min(out_w as f32 - 1.0) as u32;
            let min_y = y0.min(y1).min(y2).floor().max(0.0) as u32;
            let max_y = y0.max(y1).max(y2).ceil().min(out_h as f32 - 1.0) as u32;

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let w0 = ((y1 - y2) * (fx - x2) + (x2 - x1) * (fy - y2)) / denom;
                    let w1 = ((y2 - y0) * (fx - x2) + (x0 - x2) * (fy - y2)) / denom;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                        continue;
                    }
                    let z = w0 * z0 + w1 * z1 + w2 * z2;
                    let z_idx = (py * out_w + px) as usize;
                    if z <= z_buf[z_idx] {
                        continue;
                    }
                    let s = (w0 * s0 + w1 * s1 + w2 * s2).clamp(0.0, 0.9999);
                    let t = (w0 * t0 + w1 * t1 + w2 * t2).clamp(0.0, 0.9999);
                    let (tu, tv) = uv.uv(s, t);
                    let tex = skin.sample(tu, tv);
                    if tex[3] < 20 {
                        continue;
                    }
                    let c_idx = z_idx * 4;
                    let r = (tex[0] as f32 * shade).min(255.0) as u8;
                    let g = (tex[1] as f32 * shade).min(255.0) as u8;
                    let b = (tex[2] as f32 * shade).min(255.0) as u8;
                    if overlay && tex[3] < 250 {
                        let a = tex[3] as f32 / 255.0;
                        let inv = 1.0 - a;
                        color_buf[c_idx] = (r as f32 * a + color_buf[c_idx] as f32 * inv) as u8;
                        color_buf[c_idx + 1] =
                            (g as f32 * a + color_buf[c_idx + 1] as f32 * inv) as u8;
                        color_buf[c_idx + 2] =
                            (b as f32 * a + color_buf[c_idx + 2] as f32 * inv) as u8;
                        color_buf[c_idx + 3] = color_buf[c_idx + 3].max(tex[3]);
                    } else {
                        color_buf[c_idx] = r;
                        color_buf[c_idx + 1] = g;
                        color_buf[c_idx + 2] = b;
                        color_buf[c_idx + 3] = 255;
                        z_buf[z_idx] = z;
                    }
                }
            }
        }
    };

    // Helper: add a box centered at (ox, oy, oz) with size (w, h, d) and standard Minecraft box UV layout.
    let mut draw_box = |ox: f32,
                        oy: f32,
                        oz: f32,
                        w: f32,
                        h: f32,
                        d: f32,
                        expand: f32,
                        uv_x: f32,
                        uv_y: f32,
                        tw: f32,
                        th: f32,
                        td: f32,
                        mirror: bool,
                        overlay: bool| {
        let hx = w * 0.5 + expand;
        let hy = h * 0.5 + expand;
        let hz = d * 0.5 + expand;

        let x0 = ox - hx;
        let x1 = ox + hx;
        let y0 = oy - hy;
        let y1 = oy + hy;
        let z0 = oz - hz;
        let z1 = oz + hz;

        let mk = |u: f32, v: f32, rw: f32, rh: f32| {
            let r = UvRect::new(u, v, rw, rh);
            if mirror { r.mirrored() } else { r }
        };

        let front_uv = mk(uv_x + td, uv_y + td, tw, th);
        let back_uv = mk(uv_x + td + tw + td, uv_y + td, tw, th);
        let right_uv = mk(uv_x, uv_y + td, td, th);
        let left_uv = mk(uv_x + td + tw, uv_y + td, td, th);
        let top_uv = mk(uv_x + td, uv_y, tw, td);
        let bottom_uv = mk(uv_x + td + tw, uv_y, tw, td);

        // Front (+Z)
        draw_quad(
            [
                Vec3::new(x0, y1, z1),
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x0, y0, z1),
            ],
            front_uv,
            overlay,
        );
        // Back (-Z)
        draw_quad(
            [
                Vec3::new(x1, y1, z0),
                Vec3::new(x0, y1, z0),
                Vec3::new(x0, y0, z0),
                Vec3::new(x1, y0, z0),
            ],
            back_uv,
            overlay,
        );
        // Right side (-X in character space when facing +Z)
        draw_quad(
            [
                Vec3::new(x0, y1, z0),
                Vec3::new(x0, y1, z1),
                Vec3::new(x0, y0, z1),
                Vec3::new(x0, y0, z0),
            ],
            if mirror { left_uv } else { right_uv },
            overlay,
        );
        // Left side (+X)
        draw_quad(
            [
                Vec3::new(x1, y1, z1),
                Vec3::new(x1, y1, z0),
                Vec3::new(x1, y0, z0),
                Vec3::new(x1, y0, z1),
            ],
            if mirror { right_uv } else { left_uv },
            overlay,
        );
        // Top (+Y)
        draw_quad(
            [
                Vec3::new(x0, y1, z0),
                Vec3::new(x1, y1, z0),
                Vec3::new(x1, y1, z1),
                Vec3::new(x0, y1, z1),
            ],
            top_uv,
            overlay,
        );
        // Bottom (-Y)
        draw_quad(
            [
                Vec3::new(x0, y0, z1),
                Vec3::new(x1, y0, z1),
                Vec3::new(x1, y0, z0),
                Vec3::new(x0, y0, z0),
            ],
            bottom_uv,
            overlay,
        );
    };

    let arm_w = if skin.is_slim { 3.0 } else { 4.0 };
    let arm_offset = 4.0 + arm_w * 0.5;
    let legacy = skin.is_legacy();

    // Base inner layer
    // Head: y center = 12 (top 16, bottom 8)
    draw_box(0.0, 12.0, 0.0, 8.0, 8.0, 8.0, 0.0, 0.0, 0.0, 8.0, 8.0, 8.0, false, false);
    // Torso: y center = 2 (top 8, bottom -4)
    draw_box(0.0, 2.0, 0.0, 8.0, 12.0, 4.0, 0.0, 16.0, 16.0, 8.0, 12.0, 4.0, false, false);
    // Right arm (-X)
    draw_box(-arm_offset, 2.0, 0.0, arm_w, 12.0, 4.0, 0.0, 40.0, 16.0, arm_w, 12.0, 4.0, false, false);
    // Left arm (+X)
    if legacy {
        draw_box(arm_offset, 2.0, 0.0, arm_w, 12.0, 4.0, 0.0, 40.0, 16.0, arm_w, 12.0, 4.0, true, false);
    } else {
        draw_box(arm_offset, 2.0, 0.0, arm_w, 12.0, 4.0, 0.0, 32.0, 48.0, arm_w, 12.0, 4.0, false, false);
    }
    // Right leg (-X): y center = -10 (top -4, bottom -16)
    draw_box(-2.0, -10.0, 0.0, 4.0, 12.0, 4.0, 0.0, 0.0, 16.0, 4.0, 12.0, 4.0, false, false);
    // Left leg (+X)
    if legacy {
        draw_box(2.0, -10.0, 0.0, 4.0, 12.0, 4.0, 0.0, 0.0, 16.0, 4.0, 12.0, 4.0, true, false);
    } else {
        draw_box(2.0, -10.0, 0.0, 4.0, 12.0, 4.0, 0.0, 16.0, 48.0, 4.0, 12.0, 4.0, false, false);
    }

    // Outer overlay layer
    // Hat
    draw_box(0.0, 12.0, 0.0, 8.0, 8.0, 8.0, 0.45, 32.0, 0.0, 8.0, 8.0, 8.0, false, true);
    if !legacy {
        // Jacket
        draw_box(0.0, 2.0, 0.0, 8.0, 12.0, 4.0, 0.25, 16.0, 32.0, 8.0, 12.0, 4.0, false, true);
        // Right sleeve
        draw_box(-arm_offset, 2.0, 0.0, arm_w, 12.0, 4.0, 0.25, 40.0, 32.0, arm_w, 12.0, 4.0, false, true);
        // Left sleeve
        draw_box(arm_offset, 2.0, 0.0, arm_w, 12.0, 4.0, 0.25, 48.0, 48.0, arm_w, 12.0, 4.0, false, true);
        // Right pants
        draw_box(-2.0, -10.0, 0.0, 4.0, 12.0, 4.0, 0.25, 0.0, 32.0, 4.0, 12.0, 4.0, false, true);
        // Left pants
        draw_box(2.0, -10.0, 0.0, 4.0, 12.0, 4.0, 0.25, 0.0, 48.0, 4.0, 12.0, 4.0, false, true);
    }

    image::Handle::from_rgba(out_w, out_h, color_buf)
}
