use eframe::egui::{self, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};
use std::f32::consts::PI;

/// Bespoke aerospace vector icons painted directly via `egui::Painter`.
/// Zero font-glyph fallback, uniform 1.55px geometric stroke, subtle duotone fills.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OrbitalIcon {
    Retrieve,
    Transit,
    Control,
    File,
    Media,
    Folder,
    TextLink,
    Paste,
    AppGrid,
    Radar,
    CloudBeacon,
    Shield,
    ShieldVerified,
    Usb,
    Hotspot,
    Bolt,
    AutoAccept,
    AutoSwitch,
    AutoCopy,
    Pin,
    Minimize,
    Power,
    Close,
    Terminal,
    Code,
    Archive,
    Download,
    Upload,
    Inbox,
    ChevronDown,
    ChevronUp,
    Check,
    Alert,
    ArrowForward,
    Search,
    WifiOff,
    Spark,
    CheckBoxOn,
    CheckBoxOff,
    CircleDot,
    QrDisplay,
    History,
}

fn pt(c: Pos2, s: f32, x: f32, y: f32) -> Pos2 {
    Pos2::new(c.x + (x - 12.0) * s, c.y + (y - 12.0) * s)
}

fn poly_stroke(p: &Painter, c: Pos2, s: f32, pts: &[(f32, f32)], closed: bool, st: Stroke) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(c, s, x, y)).collect();
    if closed {
        p.add(Shape::closed_line(v, st));
    } else {
        p.add(Shape::line(v, st));
    }
}

fn poly_fill(p: &Painter, c: Pos2, s: f32, pts: &[(f32, f32)], fill: Color32, st: Stroke) {
    let v: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(c, s, x, y)).collect();
    p.add(Shape::convex_polygon(v, fill, st));
}

fn arc_stroke(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, segs: usize, st: Stroke) {
    let pts: Vec<Pos2> = (0..=segs)
        .map(|i| {
            let t = i as f32 / segs as f32;
            let a = a0 + (a1 - a0) * t;
            Pos2::new(c.x + a.cos() * r, c.y + a.sin() * r)
        })
        .collect();
    p.add(Shape::line(pts, st));
}

/// Paints an aerospace-themed vector glyph centered at `center` with box extent `size`.
pub fn paint_orbital_icon(
    p: &Painter,
    center: Pos2,
    size: f32,
    kind: OrbitalIcon,
    color: Color32,
) {
    paint_orbital_icon_animated(p, center, size, kind, color, None);
}

/// Paints an aerospace-themed vector glyph with optional continuous animation phase `time_secs`.
pub fn paint_orbital_icon_animated(
    p: &Painter,
    center: Pos2,
    size: f32,
    kind: OrbitalIcon,
    color: Color32,
    time_secs: Option<f32>,
) {
    let t = time_secs.unwrap_or(0.0);
    let anim = time_secs.is_some();
    let s = size / 24.0;
    let sw = (1.55 * s).clamp(1.15, 2.2);
    let st = Stroke::new(sw, color);
    let soft = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 44);
    let mid = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 110);
    let thin = Stroke::new((sw * 0.8).max(1.0), mid);

    match kind {
        OrbitalIcon::Retrieve | OrbitalIcon::Download => {
            // Capsule chute drop arrow into chamfered landing bay
            p.line_segment([pt(center, s, 12.0, 3.5), pt(center, s, 12.0, 14.5)], st);
            poly_stroke(p, center, s, &[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)], false, st);
            poly_fill(
                p,
                center,
                s,
                &[(4.0, 16.5), (6.0, 20.0), (18.0, 20.0), (20.0, 16.5)],
                soft,
                Stroke::NONE,
            );
            poly_stroke(
                p,
                center,
                s,
                &[(4.0, 15.5), (4.0, 19.0), (6.0, 20.5), (18.0, 20.5), (20.0, 19.0), (20.0, 15.5)],
                false,
                st,
            );
        }
        OrbitalIcon::Transit => {
            // Sleek delta launch rocket silhouette
            poly_fill(
                p,
                center,
                s,
                &[(12.0, 3.0), (15.8, 9.5), (15.8, 16.0), (8.2, 16.0), (8.2, 9.5)],
                soft,
                st,
            );
            poly_stroke(p, center, s, &[(8.2, 12.5), (4.5, 16.5), (8.2, 16.0)], false, st);
            poly_stroke(p, center, s, &[(15.8, 12.5), (19.5, 16.5), (15.8, 16.0)], false, st);
            p.circle_filled(pt(center, s, 12.0, 10.0), 1.6 * s, color);
            poly_stroke(p, center, s, &[(9.8, 18.2), (12.0, 21.6), (14.2, 18.2)], false, st);
        }
        OrbitalIcon::Control => {
            // Orbital mission sliders with chamfered ticks
            for (y, kx) in [(6.5, 9.0), (12.0, 15.5), (17.5, 10.5)] {
                p.line_segment([pt(center, s, 3.5, y), pt(center, s, 20.5, y)], thin);
                let kr = Rect::from_center_size(pt(center, s, kx, y), egui::vec2(4.2 * s, 4.2 * s));
                p.rect_filled(kr, egui::CornerRadius::same(1), soft);
                p.rect_stroke(kr, egui::CornerRadius::same(1), st, StrokeKind::Inside);
            }
        }
        OrbitalIcon::File => {
            // Chamfered data manifest cartridge with telemetry lines
            poly_fill(
                p,
                center,
                s,
                &[(6.0, 3.5), (14.5, 3.5), (18.5, 7.5), (18.5, 20.5), (6.0, 20.5)],
                soft,
                st,
            );
            poly_stroke(p, center, s, &[(14.2, 3.5), (14.2, 7.8), (18.5, 7.8)], false, st);
            p.line_segment([pt(center, s, 9.0, 12.2), pt(center, s, 15.5, 12.2)], thin);
            p.line_segment([pt(center, s, 9.0, 15.6), pt(center, s, 14.0, 15.6)], thin);
        }
        OrbitalIcon::Media => {
            // Sensor frame with horizon mountain & sun dot
            let r = Rect::from_min_max(pt(center, s, 3.5, 5.0), pt(center, s, 20.5, 19.0));
            p.rect_filled(r, egui::CornerRadius::same(2), soft);
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
            poly_stroke(
                p,
                center,
                s,
                &[(5.5, 17.5), (9.8, 12.2), (13.0, 15.5), (15.8, 11.4), (19.0, 17.5)],
                false,
                st,
            );
            p.circle_filled(pt(center, s, 8.2, 9.0), 1.5 * s, color);
        }
        OrbitalIcon::Folder => {
            // Armored cargo pod bay (2 convex fills + single clean outer stroke — zero concave fan bug!)
            poly_fill(
                p,
                center,
                s,
                &[(3.5, 6.0), (10.0, 6.0), (12.0, 8.5), (3.5, 8.5)],
                soft,
                Stroke::NONE,
            );
            let body = Rect::from_min_max(pt(center, s, 3.5, 8.5), pt(center, s, 20.5, 18.8));
            p.rect_filled(body, egui::CornerRadius::ZERO, soft);
            poly_stroke(
                p,
                center,
                s,
                &[(3.5, 6.0), (10.0, 6.0), (12.0, 8.5), (20.5, 8.5), (20.5, 18.8), (3.5, 18.8)],
                true,
                st,
            );
            p.line_segment([pt(center, s, 4.5, 11.8), pt(center, s, 19.5, 11.8)], thin);
        }
        OrbitalIcon::TextLink => {
            // Dual orbital link capsules + center signal line
            poly_stroke(
                p,
                center,
                s,
                &[(9.8, 14.8), (6.5, 18.1), (4.5, 16.1), (7.8, 12.8)],
                false,
                st,
            );
            poly_stroke(
                p,
                center,
                s,
                &[(14.2, 9.2), (17.5, 5.9), (19.5, 7.9), (16.2, 11.2)],
                false,
                st,
            );
            p.line_segment([pt(center, s, 8.6, 15.4), pt(center, s, 15.4, 8.6)], st);
        }
        OrbitalIcon::Paste => {
            // Docking clipboard tray with lock bar
            let r = Rect::from_min_max(pt(center, s, 5.5, 6.0), pt(center, s, 18.5, 20.5));
            p.rect_filled(r, egui::CornerRadius::same(2), soft);
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
            let bar = Rect::from_min_max(pt(center, s, 8.5, 3.8), pt(center, s, 15.5, 7.5));
            p.rect_filled(bar, egui::CornerRadius::same(1), color);
            p.line_segment([pt(center, s, 8.6, 12.5), pt(center, s, 15.4, 12.5)], thin);
            p.line_segment([pt(center, s, 8.6, 16.0), pt(center, s, 13.4, 16.0)], thin);
        }
        OrbitalIcon::AppGrid => {
            // 2x2 orbital module grid
            for (x, y) in [(5.0, 5.0), (13.4, 5.0), (5.0, 13.4), (13.4, 13.4)] {
                let r = Rect::from_min_max(pt(center, s, x, y), pt(center, s, x + 5.6, y + 5.6));
                p.rect_filled(r, egui::CornerRadius::same(1), soft);
                p.rect_stroke(r, egui::CornerRadius::same(1), st, StrokeKind::Inside);
            }
        }
        OrbitalIcon::Radar => {
            p.circle_stroke(center, 8.6 * s, thin);
            p.circle_stroke(center, 4.8 * s, st);
            let ang = if anim { t * 2.2 } else { -PI * 0.25 };
            let tip = Pos2::new(center.x + ang.cos() * 8.2 * s, center.y + ang.sin() * 8.2 * s);
            p.line_segment([center, tip], st);
            if anim {
                let trail_a = ang - 0.55;
                arc_stroke(
                    p,
                    center,
                    6.8 * s,
                    trail_a,
                    ang,
                    8,
                    Stroke::new(
                        (sw * 1.15).max(1.2),
                        Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 72),
                    ),
                );
            }
            let blip_p = if anim { 0.55 + 0.45 * (t * 2.2).cos().abs() } else { 1.0 };
            p.circle_filled(
                pt(center, s, 16.8, 7.5),
                (1.2 + 0.55 * blip_p) * s,
                Color32::from_rgba_unmultiplied(
                    color.r(),
                    color.g(),
                    color.b(),
                    (255.0 * blip_p) as u8,
                ),
            );
        }
        OrbitalIcon::CloudBeacon => {
            // Mini Orbital Cloud + corner reticle ticks + orbiting Polaris dot
            let breathe = if anim { 1.0 + 0.08 * (t * 2.8).sin() } else { 1.0 };
            p.circle_stroke(center, 5.2 * s * breathe, st);
            p.circle_filled(center, 1.9 * s * (0.92 + 0.14 * breathe), color);
            let orbit_a = if anim { t * 1.8 - PI * 0.5 } else { -PI * 0.5 };
            let dot_c = Pos2::new(
                center.x + orbit_a.cos() * 7.2 * s,
                center.y + orbit_a.sin() * 7.2 * s,
            );
            p.circle_filled(dot_c, 1.3 * s, color);
            let pad = if anim { 8.3 + 0.65 * (t * 2.4).sin() } else { 8.6 };
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let bx = 12.0 + sx * pad;
                let by = 12.0 + sy * pad;
                poly_stroke(
                    p,
                    center,
                    s,
                    &[(bx, by - sy * 3.2), (bx, by), (bx - sx * 3.2, by)],
                    false,
                    st,
                );
            }
        }
        OrbitalIcon::Shield | OrbitalIcon::ShieldVerified => {
            poly_fill(
                p,
                center,
                s,
                &[(12.0, 3.2), (19.0, 6.0), (18.2, 13.5), (12.0, 20.5), (5.8, 13.5), (5.0, 6.0)],
                soft,
                st,
            );
            if kind == OrbitalIcon::ShieldVerified {
                poly_stroke(p, center, s, &[(8.8, 12.2), (11.2, 14.8), (15.8, 9.6)], false, st);
            } else {
                p.line_segment([pt(center, s, 12.0, 8.2), pt(center, s, 12.0, 13.2)], st);
                p.circle_filled(pt(center, s, 12.0, 16.0), 1.1 * s, color);
            }
        }
        OrbitalIcon::Usb => {
            // Precision bus plug with tri-node telemetry trace
            p.line_segment([pt(center, s, 12.0, 4.0), pt(center, s, 12.0, 19.5)], st);
            poly_stroke(p, center, s, &[(9.6, 6.6), (12.0, 3.6), (14.4, 6.6)], false, st);
            p.circle_filled(pt(center, s, 12.0, 19.2), 2.1 * s, color);
            poly_stroke(p, center, s, &[(12.0, 14.8), (7.5, 11.6), (7.5, 9.0)], false, thin);
            p.circle_filled(pt(center, s, 7.5, 8.6), 1.5 * s, color);
            poly_stroke(p, center, s, &[(12.0, 13.4), (16.5, 10.6), (16.5, 8.2)], false, thin);
            let sq = Rect::from_center_size(pt(center, s, 16.5, 7.8), egui::vec2(2.8 * s, 2.8 * s));
            p.rect_filled(sq, egui::CornerRadius::ZERO, color);
        }
        OrbitalIcon::Hotspot => {
            // Directional beacon mast + sequentially pulsing arc waves
            p.circle_filled(pt(center, s, 12.0, 12.6), 1.9 * s, color);
            p.line_segment([pt(center, s, 12.0, 14.5), pt(center, s, 12.0, 20.0)], st);
            p.line_segment([pt(center, s, 9.0, 20.0), pt(center, s, 15.0, 20.0)], thin);
            let a1 = if anim { 0.45 + 0.55 * (t * 3.4).sin().max(0.0) } else { 1.0 };
            let a2 = if anim { 0.25 + 0.75 * (t * 3.4 - 1.1).sin().max(0.0) } else { 0.52 };
            let s1 = Stroke::new(sw, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * a1) as u8));
            let s2 = Stroke::new((sw * 0.85).max(1.0), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * a2) as u8));
            arc_stroke(p, pt(center, s, 12.0, 12.6), 5.2 * s, -PI * 0.85, -PI * 0.15, 12, s1);
            arc_stroke(p, pt(center, s, 12.0, 12.6), 8.6 * s, -PI * 0.82, -PI * 0.18, 16, s2);
        }
        OrbitalIcon::Bolt => {
            // Split into 2 convex triangles so egui never corrupts the concave notch
            poly_fill(
                p,
                center,
                s,
                &[(13.5, 3.2), (6.5, 13.0), (12.2, 11.0)],
                soft,
                Stroke::NONE,
            );
            poly_fill(
                p,
                center,
                s,
                &[(11.8, 13.0), (10.5, 20.8), (17.5, 11.0)],
                soft,
                Stroke::NONE,
            );
            poly_stroke(
                p,
                center,
                s,
                &[(13.5, 3.2), (6.5, 13.0), (11.8, 13.0), (10.5, 20.8), (17.5, 11.0), (12.2, 11.0)],
                true,
                st,
            );
        }
        OrbitalIcon::AutoAccept => {
            // Lock-down bay arrow onto pad bar
            p.line_segment([pt(center, s, 12.0, 4.0), pt(center, s, 12.0, 14.2)], st);
            poly_stroke(p, center, s, &[(8.0, 10.6), (12.0, 14.6), (16.0, 10.6)], false, st);
            p.line_segment([pt(center, s, 5.5, 18.8), pt(center, s, 18.5, 18.8)], st);
        }
        OrbitalIcon::AutoSwitch => {
            // Bidirectional phase arrows
            p.line_segment([pt(center, s, 5.0, 8.8), pt(center, s, 19.0, 8.8)], st);
            poly_stroke(p, center, s, &[(15.5, 5.8), (19.0, 8.8), (15.5, 11.8)], false, st);
            p.line_segment([pt(center, s, 19.0, 15.2), pt(center, s, 5.0, 15.2)], st);
            poly_stroke(p, center, s, &[(8.5, 12.2), (5.0, 15.2), (8.5, 18.2)], false, st);
        }
        OrbitalIcon::AutoCopy => {
            let back = Rect::from_min_max(pt(center, s, 8.2, 4.2), pt(center, s, 19.0, 15.4));
            p.rect_stroke(back, egui::CornerRadius::same(1), thin, StrokeKind::Inside);
            let front = Rect::from_min_max(pt(center, s, 5.0, 8.6), pt(center, s, 15.8, 19.8));
            p.rect_filled(front, egui::CornerRadius::same(1), soft);
            p.rect_stroke(front, egui::CornerRadius::same(1), st, StrokeKind::Inside);
        }
        OrbitalIcon::Pin => {
            // Bespoke convex aerospace lock-pin (cap + stem + flange + shaft — zero self-intersection!)
            let cap = Rect::from_min_max(pt(center, s, 7.6, 4.2), pt(center, s, 16.4, 7.2));
            p.rect_filled(cap, egui::CornerRadius::same(1), soft);
            p.rect_stroke(cap, egui::CornerRadius::same(1), st, StrokeKind::Inside);
            let stem = Rect::from_min_max(pt(center, s, 10.1, 7.2), pt(center, s, 13.9, 12.2));
            p.rect_filled(stem, egui::CornerRadius::ZERO, soft);
            p.line_segment([pt(center, s, 10.1, 7.2), pt(center, s, 10.1, 12.2)], st);
            p.line_segment([pt(center, s, 13.9, 7.2), pt(center, s, 13.9, 12.2)], st);
            let flange = Rect::from_min_max(pt(center, s, 6.2, 12.2), pt(center, s, 17.8, 14.8));
            p.rect_filled(flange, egui::CornerRadius::same(1), soft);
            p.rect_stroke(flange, egui::CornerRadius::same(1), st, StrokeKind::Inside);
            p.line_segment([pt(center, s, 12.0, 14.8), pt(center, s, 12.0, 20.4)], st);
        }
        OrbitalIcon::Minimize => {
            // Clean Windows-standard horizontal minimize bar (`—`)
            p.line_segment(
                [pt(center, s, 6.0, 14.5), pt(center, s, 18.0, 14.5)],
                Stroke::new(2.0 * s, color),
            );
        }
        OrbitalIcon::Power => {
            // Authentic IEC ⏻ power symbol (open arc at top + vertical power stem — not a warning sign!)
            arc_stroke(
                p,
                pt(center, s, 12.0, 12.8),
                7.2 * s,
                -PI * 0.24,
                PI * 1.24,
                22,
                Stroke::new(1.85 * s, color),
            );
            p.line_segment(
                [pt(center, s, 12.0, 3.8), pt(center, s, 12.0, 11.4)],
                Stroke::new(1.95 * s, color),
            );
        }
        OrbitalIcon::Close => {
            p.line_segment([pt(center, s, 7.0, 7.0), pt(center, s, 17.0, 17.0)], st);
            p.line_segment([pt(center, s, 17.0, 7.0), pt(center, s, 7.0, 17.0)], st);
        }
        OrbitalIcon::Terminal => {
            let r = Rect::from_min_max(pt(center, s, 3.5, 5.0), pt(center, s, 20.5, 19.0));
            p.rect_filled(r, egui::CornerRadius::same(2), soft);
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
            poly_stroke(p, center, s, &[(7.2, 9.6), (10.5, 12.0), (7.2, 14.4)], false, st);
            p.line_segment([pt(center, s, 12.2, 14.6), pt(center, s, 16.5, 14.6)], st);
        }
        OrbitalIcon::Code => {
            poly_stroke(p, center, s, &[(9.0, 7.5), (4.5, 12.0), (9.0, 16.5)], false, st);
            poly_stroke(p, center, s, &[(15.0, 7.5), (19.5, 12.0), (15.0, 16.5)], false, st);
            p.line_segment([pt(center, s, 13.4, 6.0), pt(center, s, 10.6, 18.0)], thin);
        }
        OrbitalIcon::Archive => {
            let r = Rect::from_min_max(pt(center, s, 4.0, 5.5), pt(center, s, 20.0, 19.0));
            p.rect_filled(r, egui::CornerRadius::same(2), soft);
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
            p.line_segment([pt(center, s, 4.0, 10.0), pt(center, s, 20.0, 10.0)], thin);
            p.line_segment([pt(center, s, 10.0, 14.0), pt(center, s, 14.0, 14.0)], st);
        }
        OrbitalIcon::Upload => {
            let dy = if anim { -1.2 * (t * 2.8).sin() } else { 0.0 };
            p.line_segment([pt(center, s, 12.0, 15.2 + dy), pt(center, s, 12.0, 4.2 + dy)], st);
            poly_stroke(p, center, s, &[(7.5, 8.6 + dy), (12.0, 4.2 + dy), (16.5, 8.6 + dy)], false, st);
            p.line_segment([pt(center, s, 5.0, 19.2), pt(center, s, 19.0, 19.2)], st);
        }
        OrbitalIcon::Inbox => {
            poly_fill(
                p,
                center,
                s,
                &[(4.0, 12.5), (7.0, 5.5), (17.0, 5.5), (20.0, 12.5), (20.0, 19.0), (4.0, 19.0)],
                soft,
                st,
            );
            poly_stroke(
                p,
                center,
                s,
                &[(4.0, 12.5), (8.8, 12.5), (10.2, 15.0), (13.8, 15.0), (15.2, 12.5), (20.0, 12.5)],
                false,
                st,
            );
            if anim {
                let p_t = (t * 0.85).fract();
                let r = (3.5 + p_t * 6.5) * s;
                let a = ((1.0 - p_t) * 145.0) as u8;
                p.circle_stroke(
                    pt(center, s, 12.0, 8.5),
                    r,
                    Stroke::new(0.9 * s, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), a)),
                );
            }
        }
        OrbitalIcon::ChevronDown => {
            poly_stroke(p, center, s, &[(7.0, 9.5), (12.0, 14.5), (17.0, 9.5)], false, st);
        }
        OrbitalIcon::ChevronUp => {
            poly_stroke(p, center, s, &[(7.0, 14.5), (12.0, 9.5), (17.0, 14.5)], false, st);
        }
        OrbitalIcon::Check => {
            poly_stroke(p, center, s, &[(5.5, 12.4), (10.0, 17.0), (18.8, 7.6)], false, st);
        }
        OrbitalIcon::Alert => {
            poly_fill(
                p,
                center,
                s,
                &[(12.0, 3.4), (20.2, 12.0), (12.0, 20.6), (3.8, 12.0)],
                soft,
                st,
            );
            p.line_segment([pt(center, s, 12.0, 8.2), pt(center, s, 12.0, 13.0)], st);
            p.circle_filled(pt(center, s, 12.0, 15.8), 1.15 * s, color);
        }
        OrbitalIcon::ArrowForward => {
            p.line_segment([pt(center, s, 5.0, 12.0), pt(center, s, 18.6, 12.0)], st);
            poly_stroke(p, center, s, &[(13.2, 6.8), (18.8, 12.0), (13.2, 17.2)], false, st);
        }
        OrbitalIcon::Search => {
            p.circle_stroke(pt(center, s, 10.6, 10.6), 5.6 * s, st);
            p.line_segment([pt(center, s, 14.8, 14.8), pt(center, s, 19.6, 19.6)], st);
        }
        OrbitalIcon::WifiOff => {
            p.circle_filled(pt(center, s, 12.0, 15.8), 1.7 * s, color);
            arc_stroke(p, pt(center, s, 12.0, 15.8), 5.2 * s, -PI * 0.85, -PI * 0.15, 12, thin);
            arc_stroke(p, pt(center, s, 12.0, 15.8), 9.0 * s, -PI * 0.82, -PI * 0.18, 16, thin);
            p.line_segment([pt(center, s, 4.8, 4.8), pt(center, s, 19.2, 19.2)], st);
        }
        OrbitalIcon::Spark => {
            let pts = [
                (12.0, 3.0), (14.4, 9.6), (21.0, 12.0), (14.4, 14.4),
                (12.0, 21.0), (9.6, 14.4), (3.0, 12.0), (9.6, 9.6),
            ];
            poly_fill(p, center, s, &[(12.0, 3.0), (14.4, 12.0), (12.0, 21.0), (9.6, 12.0)], soft, Stroke::NONE);
            poly_fill(p, center, s, &[(3.0, 12.0), (12.0, 9.6), (21.0, 12.0), (12.0, 14.4)], soft, Stroke::NONE);
            poly_stroke(p, center, s, &pts, true, st);
        }
        OrbitalIcon::CheckBoxOn => {
            let r = Rect::from_min_max(pt(center, s, 4.5, 4.5), pt(center, s, 19.5, 19.5));
            p.rect_filled(r, egui::CornerRadius::same(2), soft);
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
            poly_stroke(p, center, s, &[(8.0, 12.2), (10.8, 15.0), (16.2, 9.2)], false, st);
        }
        OrbitalIcon::CheckBoxOff => {
            let r = Rect::from_min_max(pt(center, s, 4.5, 4.5), pt(center, s, 19.5, 19.5));
            p.rect_stroke(r, egui::CornerRadius::same(2), st, StrokeKind::Inside);
        }
        OrbitalIcon::CircleDot => {
            p.circle_stroke(center, 7.6 * s, st);
            p.circle_filled(center, 2.4 * s, color);
        }
        OrbitalIcon::QrDisplay => {
            // Crisp bespoke QR code matrix (3 finder eyes + data cluster — clearly SHOW QR, distinct from scanner!)
            for (fx, fy) in [(4.0_f32, 4.0_f32), (13.6, 4.0), (4.0, 13.6)] {
                let outer = Rect::from_min_size(pt(center, s, fx, fy), egui::vec2(6.4 * s, 6.4 * s));
                p.rect_filled(outer, egui::CornerRadius::same(1), soft);
                p.rect_stroke(outer, egui::CornerRadius::same(1), st, StrokeKind::Inside);
                let eye = Rect::from_center_size(outer.center(), egui::vec2(2.4 * s, 2.4 * s));
                p.rect_filled(eye, egui::CornerRadius::ZERO, color);
            }
            let pulse = if anim { 0.55 + 0.45 * (t * 3.0).sin().abs() } else { 1.0 };
            let dim = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255.0 * pulse) as u8);
            for (dx, dy, col) in [
                (13.8_f32, 13.8_f32, color),
                (17.6, 13.8, dim),
                (13.8, 17.6, dim),
                (17.6, 17.6, color),
            ] {
                let sq = Rect::from_min_size(pt(center, s, dx, dy), egui::vec2(2.6 * s, 2.6 * s));
                p.rect_filled(sq, egui::CornerRadius::ZERO, col);
            }
        }
        OrbitalIcon::History => {
            // Crisp reverse-arrow telemetry clock glyph for Mission History
            arc_stroke(p, pt(center, s, 12.5, 12.0), 7.5 * s, -PI * 0.72, PI * 0.96, 22, st);
            poly_stroke(p, center, s, &[(4.2, 7.8), (5.8, 11.4), (9.3, 10.2)], false, st);
            p.line_segment([pt(center, s, 12.5, 8.2), pt(center, s, 12.5, 12.2)], thin);
            p.line_segment([pt(center, s, 12.5, 12.2), pt(center, s, 15.8, 14.0)], thin);
        }
    }
}
