use crate::model::*;
use std::time::{Duration, Instant};

pub trait Port {
    fn write(&self, data: &[u8], timeout: u32) -> bool;
    fn read(&self, data: &mut [u8], timeout: u32) -> usize;
    fn feature(&self) -> Option<[u8; 64]>;
}

pub fn supported(vid: u16, pid: u16) -> bool {
    matches!(
        (vid, pid),
        (0x046d, ADF | ACB) | (0x3554, RADIO | CABLE) | (0x4c4a, JIELI)
    )
}
pub fn layout(pid: u16, page: u16, usage: u16, input: u16, output: u16, feature: u16) -> bool {
    match pid {
        RADIO | CABLE => page == 0xff02 && usage == 2 && input == 17 && output == 17,
        ADF => page == 0xff00 && input == 65 && output == 65,
        ACB => {
            page == 0xffc0
                && usage == 1
                && (2..=64).contains(&input)
                && output == 515
                && feature == 64
        }
        _ => false,
    }
}
fn estimate(mv: u16) -> Option<u8> {
    let curve: [(i32, i32); 10] = [
        (3400, 0),
        (3500, 5),
        (3600, 15),
        (3700, 35),
        (3750, 45),
        (3800, 55),
        (3900, 70),
        (4000, 80),
        (4100, 90),
        (4200, 100),
    ];
    if !(2500..=4600).contains(&mv) {
        return None;
    }
    let x = i32::from(mv).clamp(3400, 4200);
    for pair in curve.windows(2) {
        let (a, p) = pair[0];
        let (b, q) = pair[1];
        if x <= b {
            return Some((p + ((x - a) * (q - p) + (b - a) / 2) / (b - a)) as u8);
        }
    }
    None
}
fn voltage(data: &[u8]) -> Option<u16> {
    let mut result = None;
    for f in data.windows(7) {
        if f[..3] == [7, 0, 6] && f[3] & 128 != 0 && f[4] == 0 {
            let mv = u16::from_le_bytes([f[5], f[6]]);
            if estimate(mv).is_some() {
                return Some(mv);
            }
            result = Some(0);
        }
    }
    result
}
fn crc(data: &[u8]) -> u16 {
    let mut sum = 0;
    for &x in data {
        sum ^= (x as u16) << 8;
        for _ in 0..8 {
            sum = (sum << 1) ^ if sum & 32768 != 0 { 0x1021 } else { 0 };
        }
    }
    sum
}
fn adf(port: &impl Port) -> Result<u16, Status> {
    let exchange = |code: u8, body: &[u8], ms: u64, query: bool| {
        let mut p = [0u8; 65];
        p[1] = code;
        p[2] = body.len() as u8;
        p[5..5 + body.len()].copy_from_slice(body);
        let sum = crc(&p[1..]);
        p[3..5].copy_from_slice(&sum.to_le_bytes());
        if !port.write(&p, 450) {
            return Err(Status::Silent);
        }
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
            if left == 0 {
                break;
            }
            let n = port.read(&mut p, left);
            if n == 0 {
                break;
            }
            if query {
                if let Some(mv @ 1..) = voltage(&p[..n]) {
                    return Ok(mv);
                }
            }
        }
        Ok(0)
    };
    exchange(0x84, &[1], 50, false)?;
    let result = (|| {
        exchange(0x85, &[1], 60, false)?;
        exchange(
            0x80,
            &[
                80, 65, 6, 1, 13, 0, 0x25, 0x34, 0x12, 90, 90, 1, 0, 0, 0, 240, 0, 0, 0,
            ],
            450,
            false,
        )?;
        exchange(0x80, &[80, 65, 14, 2, 1, 0xe0], 120, false)?;
        exchange(0x80, &[80, 65, 14, 3, 2, 0xe1, 1], 120, false)?;
        exchange(0x80, &[80, 65, 14, 4, 1, 0xe0], 120, false)?;
        exchange(0x80, &[80, 65, 6, 5, 1, 0, 0x31], 450, true)
    })();
    exchange(0x85, &[2], 60, false).map_err(|_| Status::RestoreFailed)?;
    result
}
// The older bridge interrupts audio. Execute only after explicit confirmation.
// Always request exit, even if the receiver never acknowledged entry.
fn acb(port: &impl Port, input: usize) -> Result<u16, Status> {
    let send = |op: u8, data: &[u8]| {
        let mut buf = [0; 515];
        buf[..4].copy_from_slice(&[6, op, 3, data.len() as u8]);
        buf[5..5 + data.len()].copy_from_slice(data);
        port.write(&buf, 800)
            && (0..8).any(|_| port.read(&mut buf[..input], 110) >= 2 && buf[0] == 6)
    };
    let query = |cmd: &[u8], status: bool| {
        if !send(4, cmd) {
            return None;
        }
        for _ in 0..36 {
            let p = port.feature()?;
            if p[1..3] == [80, 73] {
                if status {
                    if let Some(f) = p[3..].windows(4).find(|v| v[..3] == [2, 0, 0xe3]) {
                        return Some(f[3] as u16);
                    }
                } else if let Some(mv) = voltage(&p) {
                    return Some(mv);
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        None
    };
    let mut mv = None;
    if send(1, &[]) {
        for _ in 0..12 {
            if port.feature().is_none_or(|p| p[1] == 255) {
                break;
            }
        }
        if query(&[80, 65, 14, 1, 1, 0xe3], true) == Some(1) {
            mv = query(&[80, 65, 6, 2, 1, 0, 0x31], false);
            if mv == Some(0) && send(4, &[80, 65, 14, 3, 2, 0xe1, 1]) {
                mv = query(&[80, 65, 6, 4, 1, 0, 0x31], false);
            }
        }
    }
    if !send(8, &[]) {
        return Err(Status::RestoreFailed);
    }
    mv.ok_or(Status::Silent)
}

fn mouse_reply(p: &[u8], cmd: u8) -> bool {
    p.len() == 17
        && p[..3] == [8, cmd, 0]
        && p.iter().fold(0u8, |a, b| a.wrapping_add(*b)) == 0x55
        && p[3..16].iter().any(|v| *v != 0)
        && match cmd {
            3 => p[6] <= 1,
            4 => p[6] <= 100 && p[7] <= 1,
            _ => false,
        }
}
fn mouse(port: &impl Port, cmd: u8) -> Option<[u8; 17]> {
    let mut p = [0; 17];
    p[0] = 8;
    p[1] = cmd;
    p[16] = 0x55 - 8 - cmd;
    if !port.write(&p, 400) {
        return None;
    }
    for _ in 0..4 {
        let n = port.read(&mut p, 180);
        if mouse_reply(&p[..n], cmd) {
            return Some(p);
        }
    }
    None
}
pub fn measure(port: &impl Port, pid: u16, input: u16, manual: bool) -> Reading {
    let mut r = Reading {
        pid,
        status: Status::Silent,
        ..Default::default()
    };
    match pid {
        RADIO | CABLE => {
            if pid == RADIO && mouse(port, 3).is_some_and(|p| p[6] == 0) {
                return r;
            }
            if let Some(p) = mouse(port, 4) {
                r.level = p[6];
                r.charging = p[7] == 1;
                r.status = Status::Ready
            }
        }
        ACB if !manual => r.status = Status::Manual,
        ADF | ACB => {
            let mv = if pid == ADF {
                adf(port)
            } else {
                acb(port, input as usize)
            };
            match mv {
                Ok(mv) => {
                    if let Some(level) = estimate(mv) {
                        r.mv = mv;
                        r.level = level;
                        r.status = Status::Ready
                    }
                }
                Err(s) => r.status = s,
            }
        }
        _ => r.status = Status::Unavailable,
    }
    r
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[test]
    fn battery() {
        assert_eq!(crc(b"123456789"), 0x31c3);
        assert_eq!(estimate(3720), Some(39));
        assert_eq!(estimate(3735), Some(42));
        assert_eq!(estimate(3744), Some(44));
        assert_eq!(estimate(210), None);
        for i in 2501..=4600 {
            assert!(estimate(i) >= estimate(i - 1))
        }
        assert_eq!(voltage(&[7, 0, 6, 130, 0, 50, 16]), Some(4146));
        assert_eq!(voltage(&[7, 0, 6, 130, 0, 50]), None);
        assert!(supported(0x3554, RADIO) && !supported(0x3554, ACB));
        assert!(layout(ADF, 0xff00, 1, 65, 65, 0) && !layout(ACB, 0xffc0, 1, 8, 64, 64));
        assert!(layout(CABLE, 0xff02, 2, 17, 17, 0) && !layout(RADIO, 0xff03, 2, 17, 17, 0));
    }
    #[test]
    fn mouse_bounds() {
        let mut p = [0; 17];
        p[0] = 8;
        p[1] = 4;
        p[16] = 0x49;
        assert!(!mouse_reply(&p, 4));
        p[5] = 2;
        for i in 0..=101 {
            for c in 0..=2 {
                p[6] = i;
                p[7] = c;
                p[16] = 0x49u8.wrapping_sub(2 + i + c);
                assert_eq!(mouse_reply(&p, 4), i <= 100 && c <= 1);
                p[16] ^= 1;
                assert!(!mouse_reply(&p, 4));
            }
        }
    }
    #[derive(Default)]
    struct Fake(RefCell<Vec<Vec<u8>>>);
    impl Port for Fake {
        fn write(&self, d: &[u8], _: u32) -> bool {
            self.0.borrow_mut().push(d.to_vec());
            true
        }
        fn read(&self, d: &mut [u8], _: u32) -> usize {
            let q = self.0.borrow();
            let a = q.last().unwrap();
            if a.len() == 65 && a[11] == 0x31 {
                d[..7].copy_from_slice(&[7, 0, 6, 128, 0, 136, 14]);
                return 7;
            }
            if d.len() == 17 {
                d.fill(0);
                d[0] = 8;
                d[1] = a[1];
                d[6] = if a[1] == 3 { 1 } else { 35 };
                d[7] = 1;
                d[16] = 0x55 - 9 - a[1] - d[6];
                return 17;
            }
            0
        }
        fn feature(&self) -> Option<[u8; 64]> {
            None
        }
    }
    #[test]
    fn sessions() {
        let f = Fake::default();
        assert_eq!(measure(&f, ACB, 8, false).status, Status::Manual);
        assert!(f.0.borrow().is_empty());
        assert_eq!(measure(&f, ACB, 8, true).status, Status::RestoreFailed);
        assert_eq!(f.0.borrow().last().unwrap()[1], 8);
        assert_eq!(measure(&f, ADF, 65, false).level, 39);
        assert_eq!(f.0.borrow().last().unwrap()[5], 2);
        let m = measure(&f, RADIO, 17, false);
        assert_eq!(m.level, 35);
        assert!(m.charging);
    }
}
