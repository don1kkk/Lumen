use std::ffi::c_void;
use std::{fs::File, io, os::windows::io::AsRawHandle};
#[link(name = "kernel32")]
extern "system" {
    fn DeviceIoControl(
        h: *mut c_void,
        code: u32,
        input: *const u8,
        len: u32,
        out: *mut u8,
        size: u32,
        n: *mut u32,
        ov: *mut c_void,
    ) -> i32;
}
fn call(f: &File, code: u32, input: &[u8], out: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    // Synchronous handle. Both buffers live until completion.
    let ok = unsafe {
        DeviceIoControl(
            f.as_raw_handle(),
            code,
            input.as_ptr(),
            input.len() as _,
            out.as_mut_ptr(),
            out.len() as _,
            &mut n,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(n as _)
    }
}
fn u64at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
fn word(b: &[u8], i: usize) -> usize {
    u16::from_le_bytes([b[i], b[i + 1]]) as _
}
pub struct Record {
    pub id: u64,
    pub parent: u64,
    pub name: String,
    pub attrs: u32,
    pub reason: u32,
}
pub fn scan(
    drive: char,
    checkpoint: Option<(u64, u64)>,
    mut visit: impl FnMut(Record),
) -> io::Result<(u64, u64)> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    if !drive.is_ascii_alphabetic() {
        return Err(bad());
    }
    let f = File::open(format!(r"\\.\{}:", drive))?;
    let mut buf = vec![0; 128];
    if call(&f, 0x900f4, &[], &mut buf)? < 56 {
        return Err(bad());
    }
    let journal = u64at(&buf, 0);
    let end = u64at(&buf, 16);
    let mut input = vec![0; 24];
    let code = if let Some((id, start)) = checkpoint {
        if id != journal || start < u64at(&buf, 8) || start > end {
            return Err(bad());
        }
        if start == end {
            return Ok((journal, end));
        }
        input.resize(40, 0);
        input[..8].copy_from_slice(&start.to_le_bytes());
        input[8..12].fill(255);
        input[32..].copy_from_slice(&journal.to_le_bytes());
        0x900bb
    } else {
        input[16..].copy_from_slice(&end.to_le_bytes());
        0x900b3
    };
    buf.resize(
        if checkpoint.is_some() {
            65536
        } else {
            1024 * 1024
        },
        0,
    );
    loop {
        let n = match call(&f, code, &input, &mut buf) {
            Err(e) if e.raw_os_error() == Some(38) && checkpoint.is_none() => break,
            r => r?,
        };
        if n < 8 {
            return Err(bad());
        }
        let next = u64at(&buf, 0);
        let mut b = &buf[8..n];
        while !b.is_empty() {
            if b.len() < 60 || word(b, 4) != 2 {
                return Err(bad());
            }
            let len = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
            let off = word(b, 58);
            let size = word(b, 56);
            if off < 60 || off + size > len || len > b.len() || size % 2 != 0 {
                return Err(bad());
            }
            let name = String::from_utf16_lossy(
                &b[off..off + size]
                    .chunks_exact(2)
                    .map(|x| word(x, 0) as u16)
                    .collect::<Vec<_>>(),
            );
            visit(Record {
                id: u64at(b, 8),
                parent: u64at(b, 16),
                name,
                attrs: u32::from_le_bytes(b[52..56].try_into().unwrap()),
                reason: if checkpoint.is_some() {
                    u32::from_le_bytes(b[40..44].try_into().unwrap())
                } else {
                    0
                },
            });
            b = &b[len..];
        }
        if checkpoint.is_some() && next >= end {
            return Ok((journal, next));
        }
        if next <= u64at(&input, 0) {
            return Err(bad());
        }
        input[..8].copy_from_slice(&next.to_le_bytes());
    }
    Ok((journal, end))
}
