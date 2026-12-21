use crate::{model::*, paint::*};
use windows::core::Result;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Action {
    #[default]
    None,
    Drag,
    Mini,
    Pin,
    Menu,
    Refresh,
    Tone,
    Startup,
    Alerts,
    Quiet,
    Interval,
    Tray,
    Taskbar,
    Exit,
    Headset,
}
#[derive(Default)]
pub struct View {
    pub opts: Options,
    pub readings: [Reading; 2],
    pub history: [History; 2],
    pub demo: bool,
    pub busy: bool,
    pub settings: bool,
    pub pinned: bool,
    pub startup: bool,
    pub hover: Action,
    pub stamp: String,
    pub manual: String,
}
const WHITE: u32 = color(0xfafaff);
const BLACK: u32 = color(0x10131e);
const RED: u32 = color(0xff5167);
fn accent(i: usize, r: Reading, dark: bool) -> u32 {
    let colors = if dark {
        [0xd81941, 0x5846d9, 0x007956, 0xc64600]
    } else {
        [0xff576a, 0xb29aff, 0x43efb5, 0xff9748]
    };
    color(
        colors[if r.charging {
            2
        } else if r.valid() && r.level <= 20 {
            3
        } else {
            i
        }],
    )
}
const STYLE: [&str; 5] = [
    "С цифрами",
    "С полоской",
    "Только цифры",
    "Скрыты",
    "В строку",
];
const TONES: [&str; 3] = ["Белый", "Тёмный", "По теме"];
impl Frame {
    pub fn enable_controls(&mut self, dpi: i32, view: &View) {
        for (y, row) in self.data.chunks_exact_mut(self.w as usize * 4).enumerate() {
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                if pixel[3] == 0
                    && view.hit(x as i32 * 96 / dpi, y as i32 * 96 / dpi) != Action::None
                {
                    pixel[3] = 1;
                }
            }
        }
    }
}
impl View {
    pub fn mini(&self) -> bool {
        self.opts.mini && !self.settings
    }
    pub fn size(&self) -> (i32, i32) {
        if self.mini() {
            (242, 62)
        } else if self.settings {
            (360, 382)
        } else {
            (360, 260)
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Action {
        use Action::*;
        let (w, h) = self.size();
        if x < 0 || y < 0 || x >= w || y >= h {
            return None;
        }
        if self.mini() {
            return if x >= 205 { Mini } else { Drag };
        }
        if y < 56 {
            return match x {
                0..=208 => Drag,
                209..=242 => Tone,
                243..=278 => Mini,
                279..=314 => Pin,
                _ => Menu,
            };
        }
        if self.settings {
            match y {
                56..=90 => Startup,
                91..=125 => Alerts,
                126..=160 => Quiet,
                161..=195 => Interval,
                196..=230 => Tray,
                231..=265 => Tone,
                329..=379 if x >= 240 => Exit,
                329..=379 if x < 200 => Taskbar,
                _ => None,
            }
        } else {
            match y {
                60..=132 if self.readings[0].pid == ACB => Headset,
                211..=255 if x >= 216 => Refresh,
                _ => None,
            }
        }
    }
    pub fn description(&self, i: usize) -> String {
        let r = self.readings[i];
        if !r.valid() {
            if r.status == Status::Missing && self.busy {
                return "Идёт поиск…".into();
            }
            if r.status == Status::Unknown {
                return format!("{} · {:04X}", r.status_text(), r.pid);
            }
            return r.status_text().into();
        }
        let mut desc = match r.pid {
            ACB => format!("Вручную {} · {} мВ", self.manual, r.mv),
            ADF => format!("LIGHTSPEED · {} мВ", r.mv),
            CABLE => "USB".into(),
            _ => "2,4 ГГц".into(),
        };
        if r.charging {
            desc.push_str(" · Зарядка")
        }
        desc
    }
    pub fn dark(&self, pale: bool) -> bool {
        self.opts.ink == 1 || (self.opts.ink == 2 && pale)
    }
    pub fn panel(&self, e: &Engine, dpi: i32, pale: bool) -> Result<Frame> {
        let dark = self.dark(pale);
        let ink = if dark { BLACK } else { WHITE };
        let dim = if dark {
            color(0x383c4c)
        } else {
            color(0xd9dce6)
        };
        let track = if dark { 0x420b0c11 } else { 0x58ffffff };
        let tint = |id| {
            if self.hover == id {
                accent(0, self.readings[0], dark)
            } else {
                ink
            }
        };
        let mut frame = e.draw(self.size(), dpi, |c| {
            if self.mini() {
                for i in 0..2 {
                    let r = self.readings[i];
                    let x = 27 + i as i32 * 99;
                    let hue = accent(i, r, dark);
                    let cx = x as f32;
                    c.ring(cx, 31., 16., 2., 100, track);
                    if r.valid() {
                        c.ring(cx, 31., 16., 2., r.level, hue)
                    }
                    c.device(i, cx, 31., 0.76, ink, hue);
                    c.text(&r.amount(), x + 23, 30, 57, 17., 500, ink, LEFT);
                }
                c.line(
                    &[(211., 27.), (218., 34.), (225., 27.)],
                    1.7,
                    tint(Action::Mini),
                );
                return;
            }
            c.line(
                &[
                    (18., 30.),
                    (27., 30.),
                    (33., 18.),
                    (31., 40.),
                    (38., 28.),
                    (47., 28.),
                ],
                2.6,
                RED,
            );
            c.text(
                if self.settings {
                    "Настройки"
                } else {
                    "Pulse"
                },
                58,
                28,
                150,
                21.,
                600,
                ink,
                LEFT,
            );
            if self.demo && !self.settings {
                c.text("Демо", 122, 29, 64, 12., 400, dim, LEFT)
            }
            let tone = tint(Action::Tone);
            c.ring(226., 29., 5., 1.5, 100, tone);
            for k in 0..8 {
                let t = k as f32 * std::f32::consts::FRAC_PI_4;
                c.line(
                    &[
                        (226. + t.cos() * 8., 29. + t.sin() * 8.),
                        (226. + t.cos() * 9.5, 29. + t.sin() * 9.5),
                    ],
                    1.4,
                    tone,
                );
            }
            let mini = tint(Action::Mini);
            c.line(
                &[
                    (253., 28.),
                    (253., 34.),
                    (269., 34.),
                    (269., 24.),
                    (253., 24.),
                    (253., 28.),
                ],
                1.55,
                mini,
            );
            c.line(&[(262., 31.), (266., 31.)], 1.6, mini);
            let pin = if self.pinned { RED } else { tint(Action::Pin) };
            c.line(
                &[
                    (292., 21.),
                    (302., 21.),
                    (301., 29.),
                    (305., 32.),
                    (289., 32.),
                    (293., 29.),
                    (292., 21.),
                ],
                1.5,
                pin,
            );
            c.line(&[(297., 32.), (297., 38.)], 1.5, pin);
            let menu = tint(Action::Menu);
            if self.settings {
                c.line(&[(335., 22.), (328., 29.), (335., 36.)], 1.8, menu)
            } else {
                for x in [325., 332., 339.] {
                    c.dot(x, 29., 1.75, menu)
                }
            }
            if self.settings {
                for (i, (title, act, enabled)) in [
                    ("Запускать с Windows", Action::Startup, self.startup),
                    (
                        "Уведомления при 20, 10 и 5%",
                        Action::Alerts,
                        self.opts.alerts,
                    ),
                    (
                        "Тишина в полноэкранных играх",
                        Action::Quiet,
                        self.opts.quiet,
                    ),
                    ("Интервал опроса", Action::Interval, false),
                    ("Вид у часов", Action::Tray, false),
                    ("Цвет текста", Action::Tone, false),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 73 + i as i32 * 35;
                    c.text(title, 20, y, 263, 14., 450, tint(act), LEFT);
                    if i < 3 {
                        c.rect(
                            303.,
                            y as f32 - 9.,
                            36.,
                            18.,
                            9.,
                            if enabled { RED } else { track },
                        );
                        c.dot(
                            if enabled { 330. } else { 312. },
                            y as f32,
                            6.1,
                            if enabled { WHITE } else { ink },
                        );
                    } else {
                        let v = match i {
                            3 => {
                                if self.opts.slow {
                                    "5 минут"
                                } else {
                                    "1 минута"
                                }
                            }
                            4 => STYLE[self.opts.style as usize],
                            _ => TONES[self.opts.ink as usize],
                        };
                        c.text(
                            &format!("{}   ›", v),
                            190,
                            y,
                            149,
                            14.,
                            500,
                            tint(act),
                            RIGHT,
                        )
                    }
                }
                for i in 0..2 {
                    let x = 20 + i as i32 * 170;
                    let s = &self.history[i].samples;
                    let title = if s.len() >= 2 {
                        format!(
                            "{}   {} п.п.",
                            if i == 0 { "G435" } else { "V6" },
                            s.last().unwrap().1 as i32 - s[0].1 as i32
                        )
                    } else {
                        format!("{}   ·   сбор данных", if i == 0 { "G435" } else { "V6" })
                    };
                    c.text(&title, x, 283, 150, 12., 400, dim, LEFT);
                    if s.len() > 1 {
                        let pts = s
                            .iter()
                            .enumerate()
                            .map(|(j, (_, p))| {
                                (
                                    x as f32 + j as f32 * 145. / (s.len() - 1) as f32,
                                    324. - *p as f32 * 0.25,
                                )
                            })
                            .collect::<Vec<_>>();
                        c.line(&pts, 2., accent(i, self.readings[i], dark));
                    }
                }
                c.text(
                    "Панель задач  ↗",
                    20,
                    351,
                    170,
                    14.,
                    500,
                    tint(Action::Taskbar),
                    LEFT,
                );
                c.text("Выйти", 235, 351, 104, 14., 500, tint(Action::Exit), RIGHT);
                return;
            }
            for (i, name) in NAMES.iter().enumerate() {
                let r = self.readings[i];
                let y = 94 + i as i32 * 76;
                let hue = accent(i, r, dark);
                c.ring(46., y as f32, 26., 3., 100, track);
                if r.valid() {
                    c.ring(46., y as f32, 26., 3.2, r.level, hue)
                }
                c.device(i, 46., y as f32, 1.08, ink, hue);
                let text = if i == 0 && self.hover == Action::Headset {
                    RED
                } else {
                    ink
                };
                c.text(name, 89, y - 11, 155, 17., 500, text, LEFT);
                c.text(&self.description(i), 89, y + 13, 190, 12.5, 400, dim, LEFT);
                let left = self.history[i].left().filter(|_| r.valid() && !r.charging);
                let amount = r.amount();
                let big = if r.valid() {
                    amount.trim_end_matches('%')
                } else {
                    "—"
                };
                let yy = if left.is_some() { y - 8 } else { y };
                let value = if !r.valid() {
                    dim
                } else if r.charging || r.level <= 20 {
                    hue
                } else {
                    ink
                };
                c.text(
                    big,
                    241,
                    yy - 1,
                    if r.valid() { 79 } else { 98 },
                    29.,
                    500,
                    value,
                    RIGHT,
                );
                if r.valid() {
                    c.text("%", 322, yy + 3, 21, 17., 400, value, LEFT)
                }
                if let Some(m) = left {
                    c.text(
                        &format!("≈ {} ч {:02} мин", m / 60, m % 60),
                        245,
                        y + 16,
                        94,
                        12.,
                        400,
                        dim,
                        RIGHT,
                    )
                }
            }
            let stamp = if self.demo {
                "Тестовые данные".into()
            } else if self.busy {
                "Обновление…".into()
            } else if self.stamp.is_empty() {
                "Ожидание".into()
            } else {
                format!("Обновлено в {}", self.stamp)
            };
            c.text(&stamp, 20, 231, 192, 13., 400, dim, LEFT);
            let refresh = tint(Action::Refresh);
            c.line(
                &[
                    (261., 227.),
                    (258., 224.),
                    (253., 224.),
                    (249., 227.),
                    (248., 232.),
                    (251., 237.),
                    (257., 238.),
                    (261., 235.),
                ],
                1.7,
                refresh,
            );
            c.line(&[(261., 222.), (261., 228.), (255., 228.)], 1.7, refresh);
            c.text("Обновить", 269, 231, 71, 14., 500, refresh, RIGHT);
        })?;
        frame.halo(dark, dpi);
        Ok(frame)
    }
    pub fn tip_title(&self, target: usize) -> String {
        let i = target.saturating_sub(1);
        format!("{}    {}", NAMES[i], self.readings[i].amount())
    }
    pub fn tip(&self, e: &Engine, dpi: i32, target: usize) -> Result<Frame> {
        let w = if target == 0 { 240 } else { 302 };
        e.draw((w, 76), dpi, |c| {
            c.rect(0., 0., w as f32, 76., 13., 0xea101116);
            for row in 0..2 {
                let i = if target == 0 { row } else { target - 1 };
                let r = self.readings[i];
                let y = 23 + row as i32 * 30;
                if row == 1 && target != 0 {
                    let text = if !r.valid() {
                        self.description(i)
                    } else if i == 0 {
                        format!(
                            "{} мВ · По напряжению  {}",
                            r.mv,
                            if r.pid == ACB {
                                &self.manual
                            } else {
                                &self.stamp
                            }
                        )
                    } else {
                        format!(
                            "{} · {}  {}",
                            if r.pid == CABLE { "USB" } else { "2,4 ГГц" },
                            if r.charging {
                                "Зарядка"
                            } else {
                                "Без зарядки"
                            },
                            self.stamp
                        )
                    };
                    c.text(&text, 16, y, w - 32, 13., 400, color(0xc8cad3), LEFT);
                } else {
                    c.text(NAMES[i], 16, y, 136, 15., 400, WHITE, LEFT);
                    let ink = if r.valid() && (r.level <= 20 || r.charging) {
                        accent(i, r, false)
                    } else {
                        WHITE
                    };
                    c.text(&r.amount(), w - 87, y, 71, 15., 450, ink, RIGHT);
                    if self.demo {
                        c.text("Демо", 128, y, 40, 10., 400, color(0xadaeb8), CENTER)
                    }
                }
            }
        })
    }
    pub fn strip(&self, e: &Engine, dpi: i32, pale: bool) -> Result<Frame> {
        e.draw((144, 30), dpi, |c| {
            for (i, r) in self.readings.iter().enumerate() {
                let x = i as i32 * 72;
                let ink = if !r.valid() {
                    color(0x83858e)
                } else if r.charging || r.level <= 20 {
                    accent(i, *r, pale)
                } else if pale {
                    BLACK
                } else {
                    WHITE
                };
                c.device(i, x as f32 + 12., 15., 0.71, ink, ink);
                c.text(&r.amount(), x + 24, 15, 48, 13., 450, ink, LEFT);
            }
        })
    }
    pub fn tile(&self, e: &Engine, i: usize, pale: bool, n: i32) -> Result<Frame> {
        let r = self.readings[i];
        let ink = if pale { BLACK } else { WHITE };
        let hue = if r.valid() {
            accent(i, r, pale)
        } else {
            color(0x969aa5)
        };
        e.draw((32, 32), 3 * n, |c| {
            let pct = if r.valid() {
                r.level.to_string()
            } else {
                "–".into()
            };
            match self.opts.style {
                1 => {
                    c.device(i, 16., 13., 1., ink, hue);
                    c.rect(2., 27., 28., 4., 2., 0x70909090);
                    if r.valid() {
                        c.rect(2., 27., 28. * r.level as f32 / 100., 4., 2., hue)
                    }
                }
                2 => c.text(
                    &pct,
                    0,
                    15,
                    32,
                    if r.level == 100 { 17. } else { 24. },
                    700,
                    ink,
                    CENTER,
                ),
                _ => {
                    c.ring(16., 16., 14., 3., 100, 0x77989898);
                    if r.valid() {
                        c.ring(16., 16., 14., 3., r.level, hue)
                    }
                    c.text(
                        &pct,
                        2,
                        15,
                        28,
                        if r.level == 100 { 14. } else { 18. },
                        650,
                        ink,
                        CENTER,
                    )
                }
            }
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn save(frame: Frame, name: &str) {
        if std::env::var_os("PULSE_PREVIEW").is_none() {
            return;
        }
        std::fs::create_dir_all("out").unwrap();
        let mut png = png::Encoder::new(
            std::fs::File::create(format!("out/{name}.png")).unwrap(),
            frame.w as u32,
            frame.h as u32,
        );
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let mut pixels = frame.data;
        for p in pixels.chunks_exact_mut(4) {
            p.swap(0, 2);
            let a = u32::from(p[3]);
            if a > 0 {
                for k in &mut p[..3] {
                    *k = ((u32::from(*k) * 255 + a / 2) / a).min(255) as u8
                }
            }
        }
        png.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
    #[test]
    fn render() {
        let e = Engine::new().unwrap();
        let mut v = View {
            readings: demo(),
            demo: true,
            ..View::default()
        };
        v.readings[0].level = 39;
        v.readings[0].mv = 3720;
        v.readings[1].level = 35;
        v.readings[1].charging = false;
        for dpi in [96, 120, 144, 192] {
            let mut f = v.panel(&e, dpi, false).unwrap();
            f.enable_controls(dpi, &v);
            assert_eq!(f.data[((137 * dpi / 96) * f.w * 4 + 3) as usize], 0);
            let blank = f.data.chunks_exact(4).filter(|p| p[3] == 0).count();
            let ink = f.data.chunks_exact(4).filter(|p| p[3] > 120).count();
            assert!(blank > f.data.len() / 8 && ink > 1500);
            for pale in [true, false] {
                let s = v.strip(&e, dpi, pale).unwrap();
                assert!(s.data.chunks_exact(4).filter(|p| p[3] > 100).count() > 100);
                for i in 0..2 {
                    v.tile(&e, i, pale, 16 * dpi / 96).unwrap();
                }
            }
        }
        save(v.panel(&e, 120, false).unwrap(), "panel");
        save(v.tip(&e, 96, 0).unwrap(), "hint");
        save(v.strip(&e, 96, true).unwrap(), "light");
        save(v.strip(&e, 96, false).unwrap(), "dark");
        v.opts.mini = true;
        save(v.panel(&e, 120, false).unwrap(), "mini");
        v.settings = true;
        save(v.panel(&e, 120, false).unwrap(), "settings");
        v.opts.mini = false;
        v.settings = false;
        v.opts.ink = 1;
        v.readings[0].level = 100;
        v.readings[1].charging = true;
        save(v.panel(&e, 96, true).unwrap(), "day");
    }
}
