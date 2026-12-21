pub const ADF: u16 = 0x0adf;
pub const ACB: u16 = 0x0acb;
pub const RADIO: u16 = 0xf5f7;
pub const CABLE: u16 = 0xf5f6;
pub const JIELI: u16 = 0x4155;
pub const NAMES: [&str; 2] = ["Logitech G435", "Scyrox V6"];

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Status {
    #[default]
    Missing,
    Silent,
    Manual,
    Unavailable,
    Busy,
    Unknown,
    RestoreFailed,
    Ready,
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Reading {
    pub status: Status,
    pub pid: u16,
    pub level: u8,
    pub charging: bool,
    pub mv: u16,
}
impl Reading {
    pub fn valid(self) -> bool {
        self.status == Status::Ready
    }
    pub fn amount(self) -> String {
        if !self.valid() {
            return "—".into();
        }
        format!("{}{}%", if self.mv > 0 { "≈" } else { "" }, self.level)
    }
    pub fn status_text(self) -> &'static str {
        match self.status {
            Status::Missing => "Не подключено",
            Status::Silent => "Нет ответа",
            Status::Manual => "Проверить вручную",
            Status::Unavailable => "Нет данных о заряде",
            Status::Busy => "Нет доступа",
            Status::Unknown => "Другой HID-интерфейс",
            Status::RestoreFailed => "Переподключи приёмник",
            Status::Ready => "",
        }
    }
}
pub fn demo() -> [Reading; 2] {
    [
        Reading {
            status: Status::Ready,
            pid: ADF,
            level: 75,
            charging: false,
            mv: 3950,
        },
        Reading {
            status: Status::Ready,
            pid: RADIO,
            level: 62,
            charging: true,
            mv: 0,
        },
    ]
}
#[derive(Default)]
pub struct History {
    pub samples: Vec<(u64, u8)>,
    last_alert: u8,
    deferred: bool,
}
impl History {
    pub fn record(&mut self, r: Reading, now: u64, alerts: bool, quiet: bool) -> bool {
        if !r.valid() {
            self.deferred = false;
            return false;
        }
        let pct = r.level;
        let band = match pct {
            0..=5 => 5,
            6..=10 => 10,
            11..=20 => 20,
            _ => 0,
        };
        if r.charging || pct > 22 {
            self.last_alert = 0
        }
        if r.charging || band == 0 || !alerts {
            self.deferred = false;
        }
        if r.charging
            || self
                .samples
                .last()
                .is_some_and(|&(t, p)| now < t || now - t > 1800 || pct > p + 2)
        {
            self.samples.clear()
        }
        if !r.charging && self.samples.last().is_none_or(|&(t, _)| now - t >= 300) {
            if self.samples.len() == 96 {
                self.samples.remove(0);
            }
            self.samples.push((now, pct));
        }
        if alerts && !r.charging && band != 0 && (self.last_alert == 0 || band < self.last_alert) {
            if quiet {
                self.deferred = true;
                return false;
            }
            self.last_alert = band;
            self.deferred = false;
            return true;
        }
        false
    }
    pub fn waiting(&self) -> bool {
        self.deferred
    }
    pub fn left(&self) -> Option<u64> {
        let &(t, a) = self.samples.first()?;
        let &(u, b) = self.samples.last()?;
        if u - t < 1800 || a < b + 3 {
            return None;
        }
        let minutes = (u - t) * b as u64 / (60 * (a - b) as u64);
        (1..60000).contains(&minutes).then_some(minutes)
    }
}

pub const STRIP: u32 = 4;
pub const HIDDEN: u32 = 3;
#[derive(Debug, PartialEq)]
pub struct Options {
    pub alerts: bool,
    pub slow: bool,
    pub style: u32,
    pub offset: i32,
    pub quiet: bool,
    pub mini: bool,
    pub ink: u32,
}
impl Default for Options {
    fn default() -> Self {
        Self::decode(7)
    }
}
impl Options {
    pub fn decode(v: u32) -> Self {
        let style = if v & 4 == 0 { HIDDEN } else { (v >> 3) & 7 };
        Self {
            alerts: v & 1 != 0,
            slow: v & 2 != 0,
            style: if style > STRIP || (v & 64 == 0 && style == 0) {
                STRIP
            } else {
                style
            },
            offset: ((v >> 8) & 32767) as i32,
            quiet: v & (1 << 23) == 0,
            mini: v & (1 << 24) != 0,
            ink: ((v >> 25) & 3) % 3,
        }
    }
    pub fn encode(&self) -> u32 {
        self.alerts as u32
            | (self.slow as u32) << 1
            | ((self.style != HIDDEN) as u32) << 2
            | self.style << 3
            | 64
            | (self.offset as u32) << 8
            | (!self.quiet as u32) << 23
            | (self.mini as u32) << 24
            | self.ink << 25
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_migrate() {
        let mut o = Options::decode(13);
        assert_eq!(o.style, 1);
        assert!(!o.slow && o.alerts && o.quiet);
        o.mini = true;
        o.ink = 2;
        o.offset = 388;
        o.quiet = false;
        assert_eq!(Options::decode(o.encode()), o);
        assert_eq!(Options::default().style, STRIP);
        assert_eq!(Options::decode(3).style, HIDDEN);
    }
    #[test]
    fn discharge_and_game() {
        let mut h = History::default();
        let mut r = demo()[0];
        r.level = 20;
        assert!(!h.record(r, 0, true, true));
        assert!(h.waiting());
        assert!(h.record(r, 60, true, false));
        assert!(!h.waiting());
        assert!(!h.record(r, 300, true, false));
        assert_eq!(h.left(), None);
        r.level = 10;
        assert!(h.record(r, 1800, true, false));
        assert_eq!(h.left(), Some(30));
        r.level = 5;
        assert!(!h.record(r, 2100, true, true));
        r.charging = true;
        assert!(!h.record(r, 2200, true, false));
        assert!(!h.waiting());
        assert_eq!(h.left(), None);
        r.charging = false;
        for t in (3000..150000).step_by(300) {
            h.record(r, t, true, false);
        }
        assert_eq!(h.samples.len(), 96);
        assert_eq!(h.left(), None)
    }
}
