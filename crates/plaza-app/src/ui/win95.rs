use eframe::egui::{self, *};

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn font(size: f32, bold: bool) -> FontId {
    if bold {
        FontId::new(size, FontFamily::Name("Bold".into()))
    } else {
        FontId::proportional(size)
    }
}

const fn rgb(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub face: Color32,
    pub text: Color32,
    pub field: Color32,
    pub select: Color32,
    pub light: Color32,
    pub shade: Color32,
    pub edge: Color32,
    pub link: Color32,
    title: [Color32; 2],
    inactive: [Color32; 2],
    caption: Color32,
    dim: Color32,
}

const fn theme(id: &'static str, name: &'static str, colors: [u32; 14]) -> Theme {
    let [
        base,
        text,
        field,
        select,
        light,
        shade,
        edge,
        link,
        a,
        b,
        c,
        d,
        caption,
        dim,
    ] = colors;
    Theme {
        id,
        name,
        face: rgb(base),
        text: rgb(text),
        field: rgb(field),
        select: rgb(select),
        light: rgb(light),
        shade: rgb(shade),
        edge: rgb(edge),
        link: rgb(link),
        title: [rgb(a), rgb(b)],
        inactive: [rgb(c), rgb(d)],
        caption: rgb(caption),
        dim: rgb(dim),
    }
}

// CSS values from src/app/styles/ui/themes. The last six colors are the
// two caption gradients and their respective foregrounds.
#[rustfmt::skip]
pub const THEMES: [Theme;10] = [
    theme("win98","Windows Standard",[0xc0c0c0,0,0xffffff,0x000080,0xffffff,0x808080,0,0x0645ad,0x000080,0x1084d0,0x808080,0xc0c0c0,0xffffff,0xc0c0c0]),
    theme("desert","Desert",[0xd5ccbb,0,0xffffff,0x008080,0xeae6dd,0xa28d68,0,0x0645ad,0x008080,0x2eb2b2,0xa28d68,0xc9ba9b,0xffffff,0xffffff]),
    theme("lilac","Lilac",[0xaea8d9,0,0xffffff,0x7830d0,0xd8d5ec,0x5a4eb1,0,0x0645ad,0x5a4eb1,0x7b6fd3,0x808080,0xa3a3a3,0xffffff,0xffffff]),
    theme("rainy","Rainy Day",[0x8098b0,0,0xffffff,0x506478,0xc0ccd8,0x4e657c,0,0x0645ad,0x4f647f,0x778ca7,0x808080,0xa3a3a3,0xffffff,0xc1ccd9]),
    theme("rose","Rose",[0xcfafb7,0,0xffffff,0x9f6070,0xe7d8dc,0x9f6070,0,0x0645ad,0x9f6070,0xc78898,0xa0a0a4,0xc8c8cc,0xffffff,0x606068]),
    theme("slate","Slate",[0x9db9c8,0,0xffffff,0x558097,0xcedce3,0x558097,0,0x0645ad,0x558097,0x7da8bf,0x808080,0xa3a3a3,0xffffff,0xc0c0c0]),
    theme("spruce","Spruce",[0xa2c8a9,0,0xffffff,0xa0a848,0xd0e3d3,0x599764,0,0x0645ad,0x599764,0x81bf8c,0x808080,0xa3a3a3,0xffffff,0xd0e3d3]),
    theme("contrast","High Contrast #1",[0,0xffffff,0,0x008000,0xc0c0c0,0x808080,0xffffff,0xffff00,0x0000ff,0x0000ff,0x00ffff,0x00ffff,0xffffff,0]),
    theme("contrast_2","High Contrast #2",[0,0x00ff00,0,0x0000ff,0xc0c0c0,0x808080,0xffffff,0xffff00,0x00ffff,0x00ffff,0x0000ff,0x0000ff,0,0xffffff]),
    theme("contrast_w","High Contrast White",[0xffffff,0,0xffffff,0,0xc0c0c0,0x808080,0x808080,0x0645ad,0,0,0xffffff,0xffffff,0xffffff,0]),
];

pub fn palette(id: &str) -> Theme {
    THEMES
        .iter()
        .find(|t| t.id == id)
        .copied()
        .unwrap_or(THEMES[0])
}

pub fn fill(ui: &Ui, r: Rect, c: Color32) {
    ui.painter().rect_filled(r, 0., c);
}
pub fn image(ui: &Ui, r: Rect, id: TextureId) {
    ui.painter()
        .image(id, r, rect(0., 0., 1., 1.), Color32::WHITE);
}

pub fn label(ui: &Ui, r: Rect, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap.max_width = r.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let at = pos2(r.left(), (r.center().y - galley.size().y / 2.).round());
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .galley(at, galley, color);
}

pub fn center(ui: &Ui, r: Rect, text: &str, font: FontId, color: Color32) {
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .text(r.center(), Align2::CENTER_CENTER, text, font, color);
}

fn rim(ui: &Ui, r: Rect, tl: Color32, br: Color32) {
    fill(ui, rect(r.left(), r.top(), r.width(), 1.), tl);
    fill(ui, rect(r.left(), r.top(), 1., r.height()), tl);
    fill(ui, rect(r.left(), r.bottom() - 1., r.width(), 1.), br);
    fill(ui, rect(r.right() - 1., r.top(), 1., r.height()), br);
}

pub fn raised(ui: &Ui, r: Rect, t: Theme) {
    fill(ui, r, t.face);
    rim(ui, r, t.light, t.edge);
    rim(
        ui,
        r.shrink(1.),
        if t.id == "win98" {
            rgb(0xdfdfdf)
        } else {
            t.face
        },
        t.shade,
    );
}

pub fn sunken(ui: &Ui, r: Rect, t: Theme, bg: Color32) {
    fill(ui, r, bg);
    rim(ui, r, t.shade, t.light);
    rim(ui, r.shrink(1.), t.edge, t.face);
}

pub fn status(ui: &Ui, r: Rect, t: Theme, icon: Option<TextureId>, text: &str) {
    rim(ui, r, t.shade, t.light);
    let mut inner = r.shrink2(vec2(5., 1.));
    if let Some(id) = icon {
        image(ui, rect(inner.left(), r.center().y - 8., 16., 16.), id);
        inner.min.x += 21.;
    }
    label(ui, inner, text, font(13., false), t.text);
}

pub fn gradient(ui: &Ui, r: Rect, colors: [Color32; 2]) {
    let mut mesh = Mesh::default();
    for (p, c) in [
        (r.left_top(), colors[0]),
        (r.right_top(), colors[1]),
        (r.right_bottom(), colors[1]),
        (r.left_bottom(), colors[0]),
    ] {
        mesh.colored_vertex(p, c);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    ui.painter().add(mesh);
}

fn response(ui: &Ui, r: Rect, sense: Sense) -> Response {
    ui.interact(
        r,
        ui.make_persistent_id((r.left().to_bits(), r.top().to_bits())),
        sense,
    )
}

pub fn button(ui: &Ui, r: Rect, t: Theme, selected: bool, paint: impl FnOnce(Rect)) -> Response {
    let resp = response(ui, r, Sense::click());
    let pressed = resp.is_pointer_button_down_on() || selected;
    if pressed {
        sunken(ui, r, t, t.face);
    } else {
        raised(ui, r, t);
    }
    if resp.has_focus() {
        let f = r.shrink(4.);
        for x in (f.left() as i32..f.right() as i32).step_by(2) {
            for y in [f.top(), f.bottom()] {
                fill(ui, rect(x as f32, y, 1., 1.), t.text);
            }
        }
        for y in (f.top() as i32..f.bottom() as i32).step_by(2) {
            for x in [f.left(), f.right()] {
                fill(ui, rect(x, y as f32, 1., 1.), t.text);
            }
        }
    }
    paint(if pressed {
        r.translate(vec2(1., 1.))
    } else {
        r
    });
    resp
}

pub fn text_button(ui: &Ui, r: Rect, t: Theme, text: &str, selected: bool) -> bool {
    button(ui, r, t, selected, |r| {
        center(ui, r, text, font(13., false), t.text)
    })
    .clicked()
}

pub fn menu(ui: &Ui, r: Rect, t: Theme, icon: TextureId, text: &str) -> bool {
    let resp = response(ui, r, Sense::click());
    if resp.is_pointer_button_down_on() {
        sunken(ui, r, t, t.face);
    } else if resp.hovered() || resp.has_focus() {
        rim(ui, r, t.light, t.shade);
    }
    image(ui, rect(r.left() + 6., r.center().y - 8., 16., 16.), icon);
    label(
        ui,
        rect(r.left() + 25., r.top(), r.width() - 26., r.height()),
        text,
        font(12.5, false),
        t.text,
    );
    resp.clicked()
}

pub fn title(
    ui: &Ui,
    t: Theme,
    title: &str,
    icon: TextureId,
    main: bool,
    lang: crate::locale::Lang,
) -> bool {
    let bounds = ui.max_rect();
    raised(ui, bounds, t);
    let r = rect(3., 3., bounds.width() - 6., 22.);
    let active = ui.input(|i| i.focused);
    gradient(ui, r, if active { t.title } else { t.inactive });
    image(ui, rect(6., 6., 16., 16.), icon);
    label(
        ui,
        rect(26., 3., r.width() - 72., 22.),
        title,
        font(14., true),
        if active { t.caption } else { t.dim },
    );
    let x = r.right() - 21.;
    if response(ui, rect(3., 3., x - 24., 22.), Sense::drag()).drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    if main
        && button(ui, rect(x - 21., 6., 19., 16.), t, false, |r| {
            fill(ui, rect(r.left() + 4., r.bottom() - 5., 8., 2.), t.text);
        })
        .on_hover_text(lang.text("Свернуть", "Minimize"))
        .clicked()
    {
        ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    button(ui, rect(x, 6., 19., 16.), t, false, |r| {
        for i in 0..8 {
            for dx in [i, 7 - i] {
                fill(
                    ui,
                    rect(r.left() + 5. + dx as f32, r.top() + 4. + i as f32, 2., 1.),
                    t.text,
                );
            }
        }
    })
    .on_hover_text(lang.text("Закрыть", "Close"))
    .clicked()
}

pub fn input(ui: &mut Ui, r: Rect, t: Theme, value: &mut String, password: bool) -> Response {
    sunken(ui, r, t, t.field);
    ui.put(
        r.shrink(3.),
        TextEdit::singleline(value)
            .font(font(14., false))
            .password(password)
            .char_limit(1024)
            .frame(false)
            .text_color(t.text)
            .desired_width(r.width() - 6.)
            .margin(1),
    )
}

pub fn progress(ui: &Ui, r: Rect, t: Theme, fraction: f32) {
    sunken(ui, r, t, t.face);
    let inner = r.shrink(3.);
    let width = (inner.width() * fraction.clamp(0., 1.)).round();
    let mut x = 0.;
    while x < width {
        fill(
            ui,
            rect(
                inner.left() + x,
                inner.top(),
                (width - x).min(7.),
                inner.height(),
            ),
            t.select,
        );
        x += 9.;
    }
}

pub fn volume(ui: &Ui, r: Rect, t: Theme, value: &mut u8, lang: crate::locale::Lang) -> Response {
    let mut resp = response(ui, r, Sense::click_and_drag());
    let start = r.left() + 6.;
    let len = r.width() - 12.;
    let old = *value;
    if let Some(pos) = resp.interact_pointer_pos() {
        *value = (((pos.x - start) / len).clamp(0., 1.) * 100.).round() as u8;
    }
    if resp.has_focus() {
        if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
            *value = value.saturating_sub(5);
        }
        if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            *value = value.saturating_add(5).min(100);
        }
    }
    if old != *value {
        resp.mark_changed();
    }
    let y = r.center().y;
    sunken(ui, rect(start, y - 3., len, 5.), t, t.edge);
    for n in 0..=10 {
        let x = start + (n as f32 * len / 10.).round();
        fill(
            ui,
            rect(x, y + 8., 1., if n % 5 == 0 { 5. } else { 3. }),
            t.shade,
        );
    }
    let x = start + (len * f32::from(*value) / 100.).round();
    raised(ui, rect(x - 6., y - 11., 12., 20.), t);
    fill(ui, rect(x - 1., y - 7., 1., 12.), t.shade);
    fill(ui, rect(x, y - 7., 1., 12.), t.light);
    resp.on_hover_text(format!("{} {}%", lang.text("Громкость", "Volume"), value))
}

pub fn swatch(ui: &Ui, r: Rect, t: Theme, chosen: bool) -> bool {
    let resp = response(ui, r, Sense::click());
    if chosen || resp.hovered() || resp.has_focus() {
        rim(ui, r, t.text, t.text);
    }
    raised(ui, r.shrink(2.), t);
    gradient(ui, r.shrink(5.), t.title);
    resp.clicked()
}
