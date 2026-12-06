use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const HEADER_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataSchema {
    pub read_min: u32,
    pub read_max: u32,
    pub write: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FirmwareImage {
    pub core: u32,
    pub address: u32,
    pub bytes: u32,
    pub offset: u32,
    pub sha256: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub release: u32,
    pub minimum_boot_version: u32,
    pub target: [u8; 32],
    pub layout: [u8; 32],
    pub data: [DataSchema; 3],
    pub images: Vec<FirmwareImage>,
}

#[derive(Clone, Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub bytes: Vec<u8>,
}

fn word(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

pub fn inspect(bytes: &[u8]) -> Result<Manifest, String> {
    if bytes.len() < HEADER_BYTES
        || bytes.len() > u32::MAX as usize
        || &bytes[..8] != b"ABDFOTA1"
        || word(bytes, 8) != 1
        || word(bytes, 12) != HEADER_BYTES as u32
        || word(bytes, 16) as usize != bytes.len()
        || word(bytes, 20) == 0
        || word(bytes, 24) != 1
        || !(1..=2).contains(&word(bytes, 28))
        || bytes[132..160]
            .iter()
            .chain(&bytes[288..508])
            .any(|b| *b != 0)
        || word(bytes, 508) != crc32(&bytes[..508])
    {
        return Err("ABD 升级包头损坏或版本不支持。".into());
    }
    let mut manifest = Manifest {
        release: word(bytes, 20),
        minimum_boot_version: word(bytes, 24),
        target: bytes[32..64].try_into().unwrap(),
        layout: bytes[64..96].try_into().unwrap(),
        data: std::array::from_fn(|i| DataSchema {
            read_min: word(bytes, 96 + i * 12),
            read_max: word(bytes, 100 + i * 12),
            write: word(bytes, 104 + i * 12),
        }),
        images: Vec::new(),
    };
    if manifest.target == [0; 32]
        || manifest.layout == [0; 32]
        || manifest
            .data
            .iter()
            .any(|v| v.read_min > v.write || v.read_max < v.write)
    {
        return Err("升级包缺少目标、分区或有效的数据版本约定。".into());
    }
    let mut next = HEADER_BYTES;
    for i in 0..2 {
        let base = 160 + i * 64;
        if i >= word(bytes, 28) as usize {
            if bytes[base..base + 64].iter().any(|b| *b != 0) {
                return Err("升级包包含未声明的镜像。".into());
            }
            continue;
        }
        let image = FirmwareImage {
            core: word(bytes, base),
            address: word(bytes, base + 4),
            bytes: word(bytes, base + 8),
            offset: word(bytes, base + 12),
            sha256: bytes[base + 16..base + 48].try_into().unwrap(),
        };
        let count = image.bytes as usize;
        let padded = count
            .checked_add(HEADER_BYTES - 1)
            .map(|n| n / HEADER_BYTES * HEADER_BYTES);
        let end = padded
            .and_then(|n| next.checked_add(n))
            .filter(|end| *end <= bytes.len());
        if image.core == 0
            || count == 0
            || image.offset as usize != next
            || end.is_none()
            || u64::from(image.address) + u64::from(image.bytes) > 0x1_0000_0000
            || bytes[base + 48..base + 64].iter().any(|b| *b != 0)
            || manifest.images.iter().any(|prior| {
                prior.core == image.core
                    || u64::from(image.address) < u64::from(prior.address) + u64::from(prior.bytes)
                        && u64::from(prior.address)
                            < u64::from(image.address) + u64::from(image.bytes)
            })
        {
            return Err("升级包镜像偏移、内核或地址范围无效。".into());
        }
        if <[u8; 32]>::from(Sha256::digest(&bytes[next..next + count])) != image.sha256
            || bytes[next + count..end.unwrap()].iter().any(|b| *b != 255)
        {
            return Err("升级包镜像校验失败。".into());
        }
        next = end.unwrap();
        manifest.images.push(image);
    }
    if next != bytes.len() {
        return Err("升级包有未声明的附加数据。".into());
    }
    Ok(manifest)
}

pub fn pack(mut manifest: Manifest, images: &[&[u8]]) -> Result<Package, String> {
    if images.len() != manifest.images.len() || !(1..=2).contains(&images.len()) {
        return Err("升级包需要一至两个已声明的内核镜像。".into());
    }
    let mut bytes = vec![0u8; HEADER_BYTES];
    for (image, payload) in manifest.images.iter_mut().zip(images) {
        image.offset = u32::try_from(bytes.len()).map_err(|_| "升级包过大。")?;
        image.bytes = u32::try_from(payload.len()).map_err(|_| "镜像过大。")?;
        image.sha256 = Sha256::digest(payload).into();
        let end = bytes
            .len()
            .checked_add(payload.len())
            .and_then(|n| n.checked_add(HEADER_BYTES - 1))
            .map(|n| n / HEADER_BYTES * HEADER_BYTES)
            .filter(|n| *n <= u32::MAX as usize)
            .ok_or("升级包过大。")?;
        bytes.extend_from_slice(payload);
        bytes.resize(end, 255);
    }
    bytes[..8].copy_from_slice(b"ABDFOTA1");
    put(&mut bytes, 8, 1);
    put(&mut bytes, 12, HEADER_BYTES as u32);
    let total = bytes.len() as u32;
    put(&mut bytes, 16, total);
    put(&mut bytes, 20, manifest.release);
    put(&mut bytes, 24, manifest.minimum_boot_version);
    put(&mut bytes, 28, images.len() as u32);
    bytes[32..64].copy_from_slice(&manifest.target);
    bytes[64..96].copy_from_slice(&manifest.layout);
    for (i, schema) in manifest.data.iter().enumerate() {
        put(&mut bytes, 96 + i * 12, schema.read_min);
        put(&mut bytes, 100 + i * 12, schema.read_max);
        put(&mut bytes, 104 + i * 12, schema.write);
    }
    for (i, image) in manifest.images.iter().enumerate() {
        let base = 160 + i * 64;
        for (offset, value) in [
            (0, image.core),
            (4, image.address),
            (8, image.bytes),
            (12, image.offset),
        ] {
            put(&mut bytes, base + offset, value);
        }
        bytes[base + 16..base + 48].copy_from_slice(&image.sha256);
    }
    let crc = crc32(&bytes[..508]);
    put(&mut bytes, 508, crc);
    let decoded = inspect(&bytes)?;
    Ok(Package {
        manifest: decoded,
        bytes,
    })
}


