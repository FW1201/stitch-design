//! Silent ISO base media file with independent JPEG frames. All frame offsets
//! are relative to the final file, and timestamps are expressed in 1/100 s.
use super::render::{Plan, movie_frames};
use anyhow::{Result, ensure};
use image::codecs::jpeg::JpegEncoder;

fn atom(out: &mut Vec<u8>, kind: &[u8; 4], body: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(kind);
    body(out);
    let len = (out.len() - start) as u32;
    out[start..start + 4].copy_from_slice(&len.to_be_bytes());
}
fn ints(out: &mut Vec<u8>, data: &[u32]) {
    for i in data {
        out.extend_from_slice(&i.to_be_bytes());
    }
}
const MATRIX: [u32; 9] = [65536, 0, 0, 0, 65536, 0, 0, 0, 1 << 30];
pub(super) fn mp4(plan: &Plan, matte: [u8; 3], seconds: u16) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    atom(&mut bytes, b"ftyp", |b| {
        b.extend_from_slice(b"isom\0\0\x02\0isomiso2mp41")
    });
    let header = bytes.len();
    bytes.extend_from_slice(b"\0\0\0\0mdat");
    let mut samples = Vec::new();
    let mut total = 0u32;
    movie_frames(plan, matte, seconds, |rgba, delay| {
        let start = bytes.len();
        let rgb = image::DynamicImage::ImageRgba8(rgba.clone()).into_rgb8();
        ensure!(rgb.dimensions() == (768, 480), "影片畫格尺寸不符");
        JpegEncoder::new_with_quality(&mut bytes, 92).encode_image(&rgb)?;
        ensure!(bytes.len() < 128 * 1024 * 1024, "影片過大，請減少針數");
        let duration = u32::from(delay.max(1));
        total += duration;
        samples.push((start as u32, (bytes.len() - start) as u32, duration));
        Ok(())
    })?;
    ensure!(!samples.is_empty(), "沒有可播放的針跡");
    let mdat = (bytes.len() - header) as u32;
    bytes[header..header + 4].copy_from_slice(&mdat.to_be_bytes());
    let n = samples.len() as u32;
    atom(&mut bytes, b"moov", |b| {
        atom(b, b"mvhd", |b| {
            ints(b, &[0, 0, 0, 100, total, 65536, 0x01000000, 0, 0]);
            ints(b, &MATRIX);
            ints(b, &[0, 0, 0, 0, 0, 0, 2]);
        });
        atom(b, b"trak", |b| {
            atom(b, b"tkhd", |b| {
                ints(b, &[7, 0, 0, 1, 0, total, 0, 0, 0, 0]);
                ints(b, &MATRIX);
                ints(b, &[768 << 16, 480 << 16]);
            });
            atom(b, b"mdia", |b| {
                atom(b, b"mdhd", |b| ints(b, &[0, 0, 0, 100, total, 0x55c40000]));
                atom(b, b"hdlr", |b| {
                    ints(b, &[0, 0]);
                    b.extend_from_slice(b"vide");
                    ints(b, &[0; 3]);
                    b.extend_from_slice(b"Stitch Design\0");
                });
                atom(b, b"minf", |b| {
                    atom(b, b"vmhd", |b| ints(b, &[1, 0, 0]));
                    atom(b, b"dinf", |b| {
                        atom(b, b"dref", |b| {
                            ints(b, &[0, 1]);
                            atom(b, b"url ", |b| ints(b, &[1]));
                        })
                    });
                    atom(b, b"stbl", |b| {
                        atom(b, b"stsd", |b| {
                            ints(b, &[0, 1]);
                            atom(b, b"jpeg", |b| {
                                ints(
                                    b,
                                    &[0, 1, 0, 0, 0, 0, (768 << 16) | 480, 72 << 16, 72 << 16, 0],
                                );
                                b.extend_from_slice(&[0, 1]);
                                b.extend_from_slice(&[0; 32]);
                                ints(b, &[0x0018ffff]);
                            });
                        });
                        atom(b, b"stts", |b| {
                            ints(b, &[0, n]);
                            for s in &samples {
                                ints(b, &[1, s.2]);
                            }
                        });
                        atom(b, b"stsc", |b| ints(b, &[0, 1, 1, 1, 1]));
                        atom(b, b"stsz", |b| {
                            ints(b, &[0, 0, n]);
                            for s in &samples {
                                ints(b, &[s.1]);
                            }
                        });
                        atom(b, b"stco", |b| {
                            ints(b, &[0, n]);
                            for s in &samples {
                                ints(b, &[s.0]);
                            }
                        });
                    });
                });
            });
        });
    });
    Ok(bytes)
}
#[test]
fn sample_timeline_and_decode() -> Result<()> {
    use super::{Kind, Point};
    let points: Vec<_> = (0..90)
        .map(|i| Point::new(i * 2, (i % 10) * 2, Kind::Sew))
        .collect();
    let data = mp4(&Plan::new(&points, &[[0, 100, 255]])?, [248, 251, 255], 4)?;
    let table = |kind: &[u8]| data.windows(4).position(|s| s == kind).unwrap();
    let u = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let count = u(table(b"stco") + 8);
    assert_eq!(count, u(table(b"stsz") + 12));
    assert!(count > 1);
    for i in 0..count {
        let at = u(table(b"stco") + 12 + 4 * i);
        let size = u(table(b"stsz") + 16 + 4 * i);
        assert_eq!(&data[at..at + 2], &[255, 216]);
        assert_eq!(&data[at + size - 2..at + size], &[255, 217]);
    }
    if let Some(out) = std::env::var_os("STITCH_TEST_MOVIE") {
        std::fs::write(out, data)?;
    }
    Ok(())
}
