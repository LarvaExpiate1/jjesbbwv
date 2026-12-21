// Only this worker opens HID paths. Recheck the descriptor with write access
// in case a hotplug replaced the device between enumeration and use.
use crate::{model::*, protocol::*};
use std::{
    mem::{size_of, zeroed},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*},
    Foundation::*,
    Storage::FileSystem::*,
    System::{Threading::*, IO::*},
};

struct Device(OwnedHandle);
impl Device {
    unsafe fn open(path: *const u16, access: u32) -> Option<Self> {
        let h = CreateFileW(
            path,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            if access == 0 { 0 } else { FILE_FLAG_OVERLAPPED },
            null_mut(),
        );
        (h != INVALID_HANDLE_VALUE).then(|| Self(OwnedHandle::from_raw_handle(h)))
    }
    unsafe fn identify(&self) -> Option<(u16, u16, HIDP_CAPS)> {
        let h = self.0.as_raw_handle();
        let mut a: HIDD_ATTRIBUTES = zeroed();
        a.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
        let mut data = 0;
        if HidD_GetAttributes(h, &mut a) == 0
            || !supported(a.VendorID, a.ProductID)
            || HidD_GetPreparsedData(h, &mut data) == 0
        {
            return None;
        }
        let mut caps = zeroed();
        let ok = HidP_GetCaps(data, &mut caps) == HIDP_STATUS_SUCCESS;
        HidD_FreePreparsedData(data);
        ok.then_some((a.VendorID, a.ProductID, caps))
    }
    unsafe fn transfer(&self, buf: *mut u8, len: usize, write: bool, ms: u32) -> usize {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            return 0;
        }
        let _guard = OwnedHandle::from_raw_handle(event);
        let h = self.0.as_raw_handle();
        let mut op: OVERLAPPED = zeroed();
        op.hEvent = event;
        let mut n = 0;
        let ok = if write {
            WriteFile(h, buf, len as u32, &mut n, &mut op)
        } else {
            ReadFile(h, buf, len as u32, &mut n, &mut op)
        };
        if ok != 0 {
            return n as usize;
        }
        if GetLastError() != ERROR_IO_PENDING {
            return 0;
        }
        let timed_out = WaitForSingleObject(event, ms) != WAIT_OBJECT_0;
        if timed_out {
            CancelIoEx(h, &op);
        }
        // Keep both buffer and OVERLAPPED alive until the kernel is finished.
        if GetOverlappedResult(h, &op, &mut n, 1) == 0 || timed_out {
            0
        } else {
            n as usize
        }
    }
}
impl Port for Device {
    fn read(&self, d: &mut [u8], ms: u32) -> usize {
        unsafe { self.transfer(d.as_mut_ptr(), d.len(), false, ms) }
    }
    fn write(&self, d: &[u8], ms: u32) -> bool {
        unsafe { self.transfer(d.as_ptr().cast_mut(), d.len(), true, ms) == d.len() }
    }
    fn feature(&self) -> Option<[u8; 64]> {
        let mut p = [0; 64];
        p[0] = 6;
        unsafe {
            (HidD_GetFeature(self.0.as_raw_handle(), p.as_mut_ptr().cast(), 64) != 0).then_some(p)
        }
    }
}
unsafe fn probe(path: *const u16, out: &mut [Reading; 2], manual: bool) {
    let Some((v, p, c)) = Device::open(path, 0).and_then(|h| h.identify()) else {
        return;
    };
    let r = &mut out[(v == 0x3554) as usize];
    if r.status == Status::RestoreFailed || (r.valid() && !(p == CABLE && r.pid == RADIO)) {
        return;
    }
    if r.status == Status::Missing {
        r.pid = p;
        r.status = if p == JIELI {
            Status::Unavailable
        } else {
            Status::Unknown
        };
    }
    let matched = |c: &HIDP_CAPS| {
        layout(
            p,
            c.UsagePage,
            c.Usage,
            c.InputReportByteLength,
            c.OutputReportByteLength,
            c.FeatureReportByteLength,
        )
    };
    if !matched(&c) {
        return;
    }
    if p == ACB && !manual {
        r.status = Status::Manual;
        r.pid = p;
        return;
    }
    if !r.valid() {
        r.pid = p;
        r.status = Status::Busy
    }
    if let Some(h) = Device::open(path, GENERIC_READ | GENERIC_WRITE) {
        if let Some((vendor, pid, caps)) = h.identify() {
            if vendor == v && pid == p && matched(&caps) {
                let next = measure(&h, p, caps.InputReportByteLength, manual);
                if next.valid() || !r.valid() {
                    *r = next
                }
            }
        }
    }
}
pub fn scan(manual: bool) -> [Reading; 2] {
    let mut out = [Reading::default(); 2];
    unsafe {
        let mut guid = zeroed();
        HidD_GetHidGuid(&mut guid);
        let list = SetupDiGetClassDevsW(
            &guid,
            null(),
            null_mut(),
            DIGCF_DEVICEINTERFACE | DIGCF_PRESENT,
        );
        if list == -1 {
            return out;
        }
        for i in 0..u32::MAX {
            let mut info: SP_DEVICE_INTERFACE_DATA = zeroed();
            info.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(list, null(), &guid, i, &mut info) == 0 {
                break;
            }
            let mut bytes = 0;
            SetupDiGetDeviceInterfaceDetailW(list, &info, null_mut(), 0, &mut bytes, null_mut());
            if !(8..=65536).contains(&bytes) {
                continue;
            }
            let mut storage = vec![0u64; bytes.div_ceil(8) as usize + 1];
            let detail = storage.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(list, &info, detail, bytes, null_mut(), null_mut())
                != 0
            {
                probe(
                    std::ptr::addr_of!((*detail).DevicePath).cast(),
                    &mut out,
                    manual,
                );
            }
        }
        SetupDiDestroyDeviceInfoList(list);
    }
    out
}
