//! An Android package (APK) written and signed on the player's PC (android.rs): a zip whose
//! stored entries are aligned as Android wants, then signed with APK Signature Scheme v2 (Android
//! 7.0 and later, the app's minimum) with an ECDSA P-256 key made on this PC.
//!
//! No Android tool is needed: the zip is written here (native libraries aligned on 16 KiB, as
//! Android 15 devices with 16 KiB pages need, everything else stored on 4 bytes, like
//! `zipalign`), and so is the signature
//! (<https://source.android.com/docs/security/features/apksigning/v2>): the zip's three sections
//! are hashed in 1 MiB chunks, the digest is signed, and the APK Signing Block goes between the
//! entries and the central directory. The certificate is a self-signed X.509 one, written here
//! too; Android only compares it with the one of the installed app, so the key must stay the same
//! from one build to the next (android.rs keeps it in the player's data folder).

use crate::error::{code_of, fail, Fail};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{DerSignature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

fn io_fail(err: Fail) -> std::io::Error {
    std::io::Error::other(String::from(err))
}

fn map_io_error(e: std::io::Error) -> String {
    let raw = e.to_string();
    if code_of(&raw).is_some() {
        raw
    } else {
        fail("android.packageFailed").detail(raw).into()
    }
}

fn checked_signed_cd_offset(cd: u64, block_len: u64) -> Result<u32, String> {
    cd.checked_add(block_len)
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| fail("apk.tooLarge").into())
}

/// Native libraries: 16 KiB pages. Everything else stored: 4 bytes.
const LIB_ALIGN: u64 = 16384;
const DATA_ALIGN: u64 = 4;
/// The extra field Android's zipalign pads with (its id, then the alignment).
const ALIGN_EXTRA_ID: u16 = 0xD935;
const V2_BLOCK_ID: u32 = 0x7109_871a;
/// ECDSA with SHA2-256 over the chunked digest.
const SIG_ECDSA_SHA256: u32 = 0x0201;
const CHUNK: usize = 1 << 20;

/// One entry of the central directory, as written.
struct Central {
    name: Vec<u8>,
    method: u16,
    crc: u32,
    compressed: u64,
    size: u64,
    offset: u64,
}

/// Where the content of an entry comes from.
pub enum Content<'a> {
    Bytes(&'a [u8]),
    File(&'a Path),
}

/// A zip written for an APK: entries one after the other, never zip64 (Android refuses an APK
/// of 4 GiB or more anyway).
pub struct ApkWriter<W: Write + Seek> {
    out: W,
    central: Vec<Central>,
}

/// The DOS date of every entry: 2026-01-01, so the same inputs give the same APK.
const DOS_TIME: u16 = 0;
const DOS_DATE: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

impl<W: Write + Seek> ApkWriter<W> {
    pub fn new(out: W) -> ApkWriter<W> {
        ApkWriter { out, central: Vec::new() }
    }

    fn pos(&mut self) -> std::io::Result<u64> {
        self.out.stream_position()
    }

    /// An entry already compressed (copied from another zip as it is).
    pub fn raw(&mut self, name: &str, method: u16, crc: u32, size: u64, data: &[u8]) -> std::io::Result<()> {
        let offset = self.pos()?;
        self.header(name.as_bytes(), method, crc, data.len() as u64, size, &[])?;
        self.out.write_all(data)?;
        self.central.push(Central { name: name.as_bytes().to_vec(), method, crc, compressed: data.len() as u64, size, offset });
        Ok(())
    }

    /// An entry stored (not compressed), aligned: libraries on 16 KiB, the rest on 4 bytes.
    pub fn stored(&mut self, name: &str, content: Content) -> std::io::Result<()> {
        let (crc, size) = match &content {
            Content::Bytes(b) => (crc32fast::hash(b), b.len() as u64),
            Content::File(p) => {
                let mut f = std::fs::File::open(p)?;
                let mut h = crc32fast::Hasher::new();
                let mut buf = vec![0u8; 1 << 20];
                let mut n_total = 0u64;
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    h.update(&buf[..n]);
                    n_total += n as u64;
                }
                (h.finalize(), n_total)
            }
        };
        if size >= u32::MAX as u64 {
            return Err(io_fail(fail("apk.tooLarge")));
        }
        let align = if name.ends_with(".so") { LIB_ALIGN } else { DATA_ALIGN };
        let offset = self.pos()?;
        let data_at = offset + 30 + name.len() as u64;
        let pad = (align - (data_at + 6) % align) % align;
        let mut extra = Vec::with_capacity(6 + pad as usize);
        extra.extend_from_slice(&ALIGN_EXTRA_ID.to_le_bytes());
        extra.extend_from_slice(&(2 + pad as u16).to_le_bytes());
        extra.extend_from_slice(&(align as u16).to_le_bytes());
        extra.resize(6 + pad as usize, 0);
        self.header(name.as_bytes(), 0, crc, size, size, &extra)?;
        match content {
            Content::Bytes(b) => self.out.write_all(b)?,
            Content::File(p) => {
                std::io::copy(&mut std::fs::File::open(p)?, &mut self.out)?;
            }
        }
        self.central.push(Central { name: name.as_bytes().to_vec(), method: 0, crc, compressed: size, size, offset });
        Ok(())
    }

    fn header(&mut self, name: &[u8], method: u16, crc: u32, compressed: u64, size: u64, extra: &[u8]) -> std::io::Result<()> {
        if compressed >= u32::MAX as u64 || self.pos()? >= u32::MAX as u64 {
            return Err(io_fail(fail("apk.tooLarge")));
        }
        let name_len = u16::try_from(name.len()).map_err(|_| io_fail(fail("apk.invalidArchive")))?;
        let extra_len = u16::try_from(extra.len()).map_err(|_| io_fail(fail("apk.invalidArchive")))?;
        let mut h = Vec::with_capacity(30 + name.len() + extra.len());
        h.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        h.extend_from_slice(&20u16.to_le_bytes()); // version needed
        h.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        h.extend_from_slice(&method.to_le_bytes());
        h.extend_from_slice(&DOS_TIME.to_le_bytes());
        h.extend_from_slice(&DOS_DATE.to_le_bytes());
        h.extend_from_slice(&crc.to_le_bytes());
        h.extend_from_slice(&(compressed as u32).to_le_bytes());
        h.extend_from_slice(&(size as u32).to_le_bytes());
        h.extend_from_slice(&name_len.to_le_bytes());
        h.extend_from_slice(&extra_len.to_le_bytes());
        h.extend_from_slice(name);
        h.extend_from_slice(extra);
        self.out.write_all(&h)
    }

    /// Writes the central directory and its end; returns the writer.
    pub fn finish(mut self) -> std::io::Result<W> {
        let start = self.pos()?;
        let mut cd = Vec::new();
        for c in &self.central {
            let name_len = u16::try_from(c.name.len()).map_err(|_| io_fail(fail("apk.invalidArchive")))?;
            let offset = u32::try_from(c.offset).map_err(|_| io_fail(fail("apk.tooLarge")))?;
            cd.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes()); // made by
            cd.extend_from_slice(&20u16.to_le_bytes()); // needed
            cd.extend_from_slice(&0x0800u16.to_le_bytes());
            cd.extend_from_slice(&c.method.to_le_bytes());
            cd.extend_from_slice(&DOS_TIME.to_le_bytes());
            cd.extend_from_slice(&DOS_DATE.to_le_bytes());
            cd.extend_from_slice(&c.crc.to_le_bytes());
            cd.extend_from_slice(&(c.compressed as u32).to_le_bytes());
            cd.extend_from_slice(&(c.size as u32).to_le_bytes());
            cd.extend_from_slice(&name_len.to_le_bytes());
            cd.extend_from_slice(&[0; 12]); // extra, comment, disk, internal attributes, external (lo)
            cd.extend_from_slice(&offset.to_le_bytes());
            cd.extend_from_slice(&c.name);
        }
        let n = u16::try_from(self.central.len()).map_err(|_| io_fail(fail("apk.tooLarge")))?;
        let cd_len = u32::try_from(cd.len()).map_err(|_| io_fail(fail("apk.tooLarge")))?;
        let cd_start = u32::try_from(start).map_err(|_| io_fail(fail("apk.tooLarge")))?;
        self.out.write_all(&cd)?;
        let mut end = Vec::with_capacity(22);
        end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        end.extend_from_slice(&[0; 4]);
        end.extend_from_slice(&n.to_le_bytes());
        end.extend_from_slice(&n.to_le_bytes());
        end.extend_from_slice(&cd_len.to_le_bytes());
        end.extend_from_slice(&cd_start.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        self.out.write_all(&end)?;
        Ok(self.out)
    }
}

// ---------- the key and the certificate ----------

/// DER: a tag, its length, its content.
fn der(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = content.len();
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let bytes: Vec<u8> = n.to_be_bytes().iter().copied().skip_while(|b| *b == 0).collect();
        out.push(0x80 | bytes.len() as u8);
        out.extend_from_slice(&bytes);
    }
    out.extend_from_slice(content);
    out
}

fn seq(parts: &[&[u8]]) -> Vec<u8> {
    der(0x30, &parts.concat())
}

/// ecdsa-with-SHA256 (1.2.840.10045.4.3.2), with no parameters.
const ECDSA_SHA256_OID: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];

/// A self-signed X.509 v3 certificate of `key`, named `name` (DER). The same key and name give
/// the same certificate: the serial comes from the public key, the dates are fixed and ECDSA
/// here is deterministic (RFC 6979).
pub fn certificate(key: &SigningKey, name: &str) -> Result<Vec<u8>, String> {
    let spki = key.verifying_key().to_public_key_der().map_err(|e| String::from(fail("android.badKey").detail(e)))?;
    let spki = spki.as_bytes();
    let mut serial: Vec<u8> = Sha256::digest(spki)[..8].to_vec();
    serial[0] &= 0x7f;
    serial[0] |= 0x01;
    let alg = seq(&[ECDSA_SHA256_OID]);
    // CN (2.5.4.3), UTF8String.
    let cn = seq(&[&[0x06, 0x03, 0x55, 0x04, 0x03], &der(0x0c, name.as_bytes())]);
    let dn = seq(&[&der(0x31, &cn)]);
    let validity = seq(&[&der(0x17, b"250101000000Z"), &der(0x18, b"20991231235959Z")]);
    let tbs = seq(&[&der(0xa0, &der(0x02, &[2])), &der(0x02, &serial), &alg, &dn, &validity, &dn, spki]);
    let sig: DerSignature = key.sign(&tbs);
    let mut bits = vec![0u8];
    bits.extend_from_slice(sig.as_bytes());
    Ok(seq(&[&tbs, &alg, &der(0x03, &bits)]))
}

// ---------- the signature ----------

fn prefixed(data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(data);
    out
}

/// The v2 digest of the three sections (bytes `[0, cd)`, the central directory, its end with
/// the directory's offset as it will be read: `cd`).
fn digest(file: &mut std::fs::File, cd: u64, cd_end: u64, eocd: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut chunks: Vec<[u8; 32]> = Vec::new();
    let mut buf = vec![0u8; CHUNK];
    let chunk = |data: &[u8], chunks: &mut Vec<[u8; 32]>| {
        let mut h = Sha256::new();
        h.update([0xa5]);
        h.update((data.len() as u32).to_le_bytes());
        h.update(data);
        chunks.push(h.finalize().into());
    };
    for (from, to) in [(0, cd), (cd, cd_end)] {
        file.seek(SeekFrom::Start(from))?;
        let mut left = to.checked_sub(from).ok_or_else(|| io_fail(fail("apk.invalidArchive")))?;
        while left > 0 {
            let n = left.min(CHUNK as u64) as usize;
            file.read_exact(&mut buf[..n])?;
            chunk(&buf[..n], &mut chunks);
            left -= n as u64;
        }
    }
    chunk(eocd, &mut chunks);
    let mut top = Sha256::new();
    top.update([0x5a]);
    top.update((chunks.len() as u32).to_le_bytes());
    for c in &chunks {
        top.update(c);
    }
    Ok(top.finalize().to_vec())
}

/// Signs the zip at `path` in place (APK Signature Scheme v2): the signing block goes between the
/// entries and the central directory, whose offset in the end record moves after it.
pub fn sign(path: &Path, key: &SigningKey, cert: &[u8]) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path).map_err(map_io_error)?;
    let len = file.metadata().map_err(map_io_error)?.len();
    if len < 22 {
        return Err(fail("apk.invalidArchive").into());
    }
    // The end record: written by ApkWriter, so last and without a comment.
    let mut eocd = [0u8; 22];
    file.seek(SeekFrom::Start(len - 22)).map_err(map_io_error)?;
    file.read_exact(&mut eocd).map_err(map_io_error)?;
    if eocd[..4] != 0x0605_4b50u32.to_le_bytes() {
        return Err(fail("apk.invalidArchive").into());
    }
    let cd = u32::from_le_bytes(eocd[16..20].try_into().unwrap()) as u64;
    let cd_end = len.checked_sub(22).ok_or_else(|| String::from(fail("apk.invalidArchive")))?;
    let cd_size = cd_end.checked_sub(cd).ok_or_else(|| String::from(fail("apk.invalidArchive")))?;
    let digest = digest(&mut file, cd, cd_end, &eocd).map_err(map_io_error)?;

    let public = key.verifying_key().to_public_key_der().map_err(|e| String::from(fail("android.badKey").detail(e)))?;
    let mut digests = SIG_ECDSA_SHA256.to_le_bytes().to_vec();
    digests.extend(prefixed(&digest));
    let signed = [prefixed(&prefixed(&digests)), prefixed(&prefixed(cert)), prefixed(&[])].concat();
    let sig: DerSignature = key.sign(&signed);
    let mut signature = SIG_ECDSA_SHA256.to_le_bytes().to_vec();
    signature.extend(prefixed(sig.as_bytes()));
    let signer = [prefixed(&signed), prefixed(&prefixed(&signature)), prefixed(public.as_bytes())].concat();
    let value = prefixed(&prefixed(&signer));

    // The block: its size, the (id, value) pair, its size again, the magic.
    let mut pair = (4 + value.len() as u64).to_le_bytes().to_vec();
    pair.extend_from_slice(&V2_BLOCK_ID.to_le_bytes());
    pair.extend_from_slice(&value);
    let size = pair.len() as u64 + 8 + 16;
    let mut block = size.to_le_bytes().to_vec();
    block.extend_from_slice(&pair);
    block.extend_from_slice(&size.to_le_bytes());
    block.extend_from_slice(b"APK Sig Block 42");

    // The central directory and its end move after the block.
    let tail_len = usize::try_from(cd_size).map_err(|_| String::from(fail("apk.tooLarge")))?;
    let mut tail = vec![0u8; tail_len];
    file.seek(SeekFrom::Start(cd)).map_err(map_io_error)?;
    file.read_exact(&mut tail).map_err(map_io_error)?;
    let mut end = eocd;
    let new_cd = checked_signed_cd_offset(cd, block.len() as u64)?;
    end[16..20].copy_from_slice(&new_cd.to_le_bytes());
    file.seek(SeekFrom::Start(cd)).map_err(map_io_error)?;
    file.write_all(&block).map_err(map_io_error)?;
    file.write_all(&tail).map_err(map_io_error)?;
    file.write_all(&end).map_err(map_io_error)?;
    file.flush().map_err(map_io_error)
}

/// A new signing key (32 random bytes from the system).
pub fn new_key() -> SigningKey {
    SigningKey::random(&mut rand_core06::OsRng)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("apk-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn aligned_zip_reads_back() {
        let dir = temp("zip");
        let lib = dir.join("libmain.so");
        std::fs::write(&lib, vec![7u8; 50_000]).unwrap();
        let path = dir.join("a.apk");
        let mut w = ApkWriter::new(std::fs::File::create(&path).unwrap());
        w.stored("AndroidManifest.xml", Content::Bytes(b"manifest")).unwrap();
        w.stored("lib/arm64-v8a/libmain.so", Content::File(&lib)).unwrap();
        w.stored("assets/game/x.pak", Content::Bytes(&[1, 2, 3])).unwrap();
        w.finish().unwrap();
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        assert_eq!(z.len(), 3);
        for i in 0..z.len() {
            let f = z.by_index(i).unwrap();
            let align = if f.name().ends_with(".so") { LIB_ALIGN } else { DATA_ALIGN };
            assert_eq!(f.data_start() % align, 0, "{}", f.name());
        }
        let mut s = Vec::new();
        z.by_name("lib/arm64-v8a/libmain.so").unwrap().read_to_end(&mut s).unwrap();
        assert_eq!(s, vec![7u8; 50_000]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn signed_zip_still_reads_and_carries_the_block() {
        let dir = temp("sign");
        let path = dir.join("a.apk");
        let mut w = ApkWriter::new(std::fs::File::create(&path).unwrap());
        w.stored("AndroidManifest.xml", Content::Bytes(b"manifest")).unwrap();
        w.finish().unwrap();
        let key = new_key();
        let cert = certificate(&key, "IE Recomp player").unwrap();
        // Same key, same certificate: an update installs over the app.
        assert_eq!(cert, certificate(&key, "IE Recomp player").unwrap());
        sign(&path, &key, &cert).unwrap();
        let data = std::fs::read(&path).unwrap();
        assert!(data.windows(16).any(|w| w == b"APK Sig Block 42"));
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut s = String::new();
        z.by_name("AndroidManifest.xml").unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "manifest");
        // An external check (Android's apksigner), when APKSIG_CHECK names a program that
        // verifies the file given (docs/development.md, Android).
        if let Ok(check) = std::env::var("APKSIG_CHECK") {
            let ok = std::process::Command::new(check).arg(&path).status().unwrap();
            assert!(ok.success());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn der_lengths() {
        assert_eq!(der(0x04, &[0; 3])[..2], [0x04, 3]);
        assert_eq!(der(0x04, &[0; 200])[..3], [0x04, 0x81, 200]);
        assert_eq!(der(0x04, &[0; 300])[..4], [0x04, 0x82, 0x01, 0x2c]);
    }

    #[test]
    fn sign_returns_structured_error_codes() {
        let dir = temp("errors");
        let key = new_key();
        let cert = certificate(&key, "IE Recomp player").unwrap();

        let short = dir.join("short.apk");
        std::fs::write(&short, b"short").unwrap();
        assert_eq!(code_of(&sign(&short, &key, &cert).unwrap_err()).as_deref(), Some("apk.invalidArchive"));

        let bad_eocd = dir.join("bad_eocd.apk");
        std::fs::write(&bad_eocd, [0u8; 64]).unwrap();
        assert_eq!(code_of(&sign(&bad_eocd, &key, &cert).unwrap_err()).as_deref(), Some("apk.invalidArchive"));

        let bad_cd = dir.join("bad_cd.apk");
        let mut raw = vec![0u8; 40];
        let eocd_at = raw.len() - 22;
        raw[eocd_at..eocd_at + 4].copy_from_slice(&0x0605_4b50u32.to_le_bytes());
        raw[eocd_at + 16..eocd_at + 20].copy_from_slice(&9999u32.to_le_bytes());
        std::fs::write(&bad_cd, &raw).unwrap();
        assert_eq!(code_of(&sign(&bad_cd, &key, &cert).unwrap_err()).as_deref(), Some("apk.invalidArchive"));

        let too_large = checked_signed_cd_offset(u32::MAX as u64 - 16, 128).unwrap_err();
        assert_eq!(code_of(&too_large).as_deref(), Some("apk.tooLarge"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
